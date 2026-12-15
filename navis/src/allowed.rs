//! Who gets an item of a definition: what `.allowed(..)` keeps after a column, a filter, a detail
//! or a field. The answer is worked out once a request, so what is refused is left out before
//! anything is read, searched, sorted or drawn.

use std::sync::Arc;

use laravel::http::Request;

use crate::page::{ErasedPage, PageContext, page_allowed};
use crate::user::{PanelUser, UserType};

/// One `.allowed(..)`, its type of user forgotten.
#[derive(Clone)]
struct Rule {
    asks: Arc<dyn Fn(&ErasedPage) -> bool + Send + Sync>,
    user: UserType,
}

/// The rules of one item, which must all let the user in; without any everyone gets it.
#[derive(Clone, Default)]
pub(crate) struct Rules(Vec<Rule>);

impl Rules {
    /// One more rule, beside those given before.
    pub(crate) fn add<U: PanelUser>(&mut self, allowed: impl Fn(&PageContext<U>) -> bool + Send + Sync + 'static) {
        self.0.push(Rule {
            asks: Arc::new(move |cx| page_allowed(&allowed, cx)),
            user: UserType::of::<U>(),
        });
    }

    pub(crate) const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The types of user the rules are written for, which the panel checks at start.
    pub(crate) fn users(&self) -> impl Iterator<Item = UserType> + '_ {
        self.0.iter().map(|rule| rule.user)
    }

    /// Whether the user of `request` gets the item; each rule is asked once a request.
    ///
    /// # Errors
    ///
    /// When the request isn't one of the panel, whose user nobody knows.
    pub(crate) fn let_in(&self, request: &Request) -> laravel::Result<bool> {
        for rule in &self.0 {
            // A rule lives as long as the panel, so its address tells it from the others.
            let question = format!("allowed:{:p}", Arc::as_ptr(&rule.asks).cast::<()>());
            let ask = || Ok((rule.asks)(&ErasedPage::current(request)?));
            if !crate::answers::answer_now(request, &question, ask)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl std::fmt::Debug for Rules {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Rules({})", self.0.len())
    }
}

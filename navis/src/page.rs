//! The application's own pages of the panel, built of [blocks](crate::block), with no HTML:
//!
//! ```ignore
//! use navis::block::{Grid, Section, Stat};
//! use navis::{Columns, Icon, Page, PageContext};
//!
//! #[navis::page(icon = Icon::ChartBar, group = "Sales", allowed = can_see_reports)]
//! async fn reports(cx: PageContext<User>) -> navis::Result<Page> {
//!     let orders = Order::query().count().await?;
//!     Ok(Page::new(cx.text("Reports"))
//!         .add(Grid::new(Columns::Three).add(Stat::new(cx.text("Orders"), orders))))
//! }
//!
//! fn can_see_reports(user: &User) -> bool {
//!     user.is_admin
//! }
//! ```
//!
//! The page is at `/admin/reports`, in the menu under its group, after the group's resources,
//! for the users `allowed` lets in; anyone else gets a 403. Its address and its name in the
//! menu come from the function's name unless `slug` and `label` say otherwise.

use std::any::{Any, TypeId};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use crate::Icon;
use crate::block::{Badge, Block};
use crate::i18n::I18n;
use crate::look::Width;

/// What a page knows about the request it answers.
pub struct PageContext<U> {
    user: Arc<U>,
    lang: String,
    query: Vec<(String, String)>,
    i18n: Arc<I18n>,
}

impl<U> PageContext<U> {
    /// The signed-in user.
    pub fn user(&self) -> &U {
        &self.user
    }

    /// The language the page is shown in, such as `uk`.
    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// A value of the page's address: `?month=2026-12` gives `query("month")`.
    pub fn query(&self, name: &str) -> Option<&str> {
        self.query
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// `text` in the user's language, from the application's translations, as the panel
    /// translates its resources' words.
    pub fn text(&self, text: &str) -> String {
        self.i18n.get(&self.lang, text, &[])
    }

    /// An amount of money as the user's language writes it, in the currency's own decimals,
    /// as a table's money columns show it: `cx.money(2061.5, Currency::USD)` is `$2,061.50`.
    pub fn money(&self, amount: f64, currency: crate::Currency) -> String {
        crate::format::Formats::new(&self.lang).money(amount, currency.code())
    }

    /// A number as the user's language writes it, with this many decimals: `12,480`.
    pub fn number(&self, value: f64, decimals: u8) -> String {
        crate::format::Formats::new(&self.lang).number(value, decimals)
    }
}

/// A page: its title, a line under it, buttons in its header and its blocks.
#[derive(Clone, Debug)]
#[must_use]
pub struct Page {
    pub(crate) title: String,
    pub(crate) description: Option<String>,
    pub(crate) actions: Vec<Block>,
    pub(crate) blocks: Vec<Block>,
    pub(crate) width: Option<Width>,
}

impl Page {
    /// A page with this title.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            description: None,
            actions: Vec::new(),
            blocks: Vec::new(),
            width: None,
        }
    }

    /// A line under the title.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// Blocks in the page's header, at its end, such as buttons.
    pub fn actions(mut self, blocks: impl IntoIterator<Item = impl Into<Block>>) -> Self {
        self.actions.extend(blocks.into_iter().map(Into::into));
        self
    }

    /// A block of the page, under the ones before it.
    #[allow(clippy::should_implement_trait, reason = "adds a block, as the page builder reads")]
    pub fn add(mut self, block: impl Into<Block>) -> Self {
        self.blocks.push(block.into());
        self
    }

    /// How wide the page's content grows, in place of the panel's: `Narrow` is 64 rem,
    /// `Medium` 72, `Wide` 80, `Full` the whole window, or a [`Length`](crate::Length).
    pub fn width(mut self, width: impl Into<Width>) -> Self {
        self.width = Some(width.into());
        self
    }
}

/// A page's context before it is known whose user it carries.
#[doc(hidden)]
pub struct ErasedPage {
    user: Arc<dyn Any + Send + Sync>,
    lang: String,
    query: Vec<(String, String)>,
    i18n: Arc<I18n>,
}

impl ErasedPage {
    pub(crate) fn new(
        user: Arc<dyn Any + Send + Sync>,
        lang: String,
        query: Vec<(String, String)>,
        i18n: Arc<I18n>,
    ) -> Self {
        Self {
            user,
            lang,
            query,
            i18n,
        }
    }

    /// The context of a page written for users of type `U`.
    ///
    /// # Errors
    ///
    /// When the panel's users are of another type, which the panel refuses at start.
    pub fn typed<U: Send + Sync + 'static>(self) -> laravel::Result<PageContext<U>> {
        let user = self
            .user
            .downcast::<U>()
            .map_err(|_| laravel::Error::msg("Navis: a page was written for another type of user"))?;
        Ok(PageContext {
            user,
            lang: self.lang,
            query: self.query,
            i18n: self.i18n,
        })
    }
}

/// How `#[navis::page]` builds a page from its context.
#[doc(hidden)]
pub type Render = fn(ErasedPage) -> Pin<Box<dyn Future<Output = laravel::Result<Page>> + Send>>;

/// How `#[navis::page]` works out a page's badge in the menu.
#[doc(hidden)]
pub type BadgeOf = fn(ErasedPage) -> Pin<Box<dyn Future<Output = laravel::Result<Option<Badge>>> + Send>>;

/// What `#[navis::page]` writes down about a page.
#[doc(hidden)]
pub struct PageRegistration {
    pub name: &'static str,
    pub slug: &'static str,
    pub label: &'static str,
    pub icon: Option<Icon>,
    pub group: Option<&'static str>,
    pub sort: i32,
    pub user: fn() -> TypeId,
    pub allowed: Option<fn(&dyn Any) -> bool>,
    pub render: Render,
    pub badge: Option<BadgeOf>,
}

inventory::collect!(PageRegistration);

impl PageRegistration {
    /// Whether `user` may open the page.
    pub(crate) fn lets_in(&self, user: &dyn Any) -> bool {
        self.allowed.is_none_or(|allowed| allowed(user))
    }
}

/// Every page the application wrote, by its address, checked against the panel's user type and
/// its resources' addresses.
///
/// # Panics
///
/// At start, when two pages, or a page and a resource, share an address, a page's address isn't
/// lower-case letters, digits, `-` and `_`, or a page was written for another type of user.
pub(crate) fn all<U: 'static>(resources: &[String]) -> BTreeMap<String, &'static PageRegistration> {
    let mut pages = BTreeMap::new();
    for page in inventory::iter::<PageRegistration> {
        let slug = page.slug;
        assert!(
            !slug.is_empty()
                && slug
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-' || ch == '_'),
            "Navis: the page `{}` has the address `{slug}`; a `slug` is lower-case letters, digits, `-` and `_`",
            page.name
        );
        assert!(
            (page.user)() == TypeId::of::<U>(),
            "Navis: the page `{}` takes a `PageContext` of another type of user than the panel's",
            page.name
        );
        assert!(
            !resources.iter().any(|resource| resource == slug),
            "Navis: the page `{}` and a resource both have the address `{slug}`; give the page another `slug`",
            page.name
        );
        let before = pages.insert(slug.to_owned(), page);
        assert!(
            before.is_none(),
            "Navis: two pages have the address `{slug}`; give one of them another `slug`"
        );
    }
    pages
}

//! The panel's search: what a handler of the application's own takes and finds,
//! [`Panel::search_using`](crate::Panel::search_using).

use std::fmt;
use std::future::Future;
use std::ops::Deref;
use std::pin::Pin;
use std::sync::Arc;

use laravel::axum::http::request::Parts;

use crate::Icon;
use crate::state::{Extract, InSearch, extract};
use crate::user::UserType;

/// The shortest term the panel looks for, in characters; `search.js` knows it too.
const SHORTEST: usize = 2;

/// The longest, as a table's own search: the rest of a longer one is dropped.
const LONGEST: usize = 200;

/// What the user typed in the panel's search, trimmed: at least two characters, at most two
/// hundred. A handler of [`Panel::search_using`](crate::Panel::search_using) takes it, and reads
/// it as a `&str`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchTerm(String);

impl SearchTerm {
    /// `typed` as a term, without the control characters a database may refuse; it may be too
    /// short to look for.
    pub(crate) fn typed(typed: &str) -> Self {
        let text = typed.replace(char::is_control, " ");
        let text: String = text.trim().chars().take(LONGEST).collect();
        Self(text.trim_end().to_owned())
    }

    pub(crate) fn is_enough(&self) -> bool {
        self.chars().count() >= SHORTEST
    }
}

impl Deref for SearchTerm {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl AsRef<str> for SearchTerm {
    fn as_ref(&self) -> &str {
        self
    }
}

impl fmt::Display for SearchTerm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self)
    }
}

#[diagnostic::do_not_recommend]
impl Extract<InSearch> for SearchTerm {
    async fn extract(parts: &mut Parts) -> laravel::Result<Self> {
        parts
            .extensions
            .get::<Self>()
            .cloned()
            .ok_or_else(|| laravel::Error::msg("Navis: a `SearchTerm` outside the panel's search"))
    }
}

/// One thing the panel's search found that isn't a record of a resource, such as a page of the
/// application's documentation:
///
/// ```ignore
/// SearchResult::new(page.title, page.url).icon(Icon::BookOpen).group("Help")
/// ```
#[derive(Clone, Debug)]
#[must_use]
pub struct SearchResult {
    pub(crate) title: String,
    pub(crate) url: String,
    pub(crate) description: Option<String>,
    pub(crate) icon: Icon,
    pub(crate) group: Option<String>,
}

impl SearchResult {
    /// A result called `title` that leads to `url`: a [`PanelAddress`](crate::PanelAddress) from
    /// [`navis::url`](crate::url), or a string for a link out of the panel. One that leads to no
    /// web page, email or phone number, such as `javascript:`, is left out.
    pub fn new(title: impl Into<String>, url: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            url: url.into(),
            description: None,
            icon: Icon::File,
            group: None,
        }
    }

    /// The line under its title.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// Its icon, a page without one.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = icon;
        self
    }

    /// The heading it stands under, translated, with the others that name it; "Other results"
    /// without one.
    pub fn group(mut self, heading: impl Into<String>) -> Self {
        self.group = Some(heading.into());
        self
    }
}

type Boxed<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// What [`Panel::search_using`](crate::Panel::search_using) takes: an async closure returning
/// `navis::Result<Vec<SearchResult>>` whose arguments are extractors.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't answer the panel's search",
    label = "not a search handler",
    note = "`search_using` takes an async closure or an `async fn` returning `navis::Result<Vec<SearchResult>>`, whose \
            arguments are extractors: `SearchTerm`, which is what was typed, `PageContext<User>` or `Inject<Docs>`; \
            a `RecordContext` doesn't fit, as a search is about no record"
)]
pub trait SearchHandler<Args>: Send + Sync + Sized + 'static {
    /// The types of user its contexts are written for.
    fn users() -> Vec<UserType>;

    /// Extracts the arguments and searches.
    fn call(self: Arc<Self>, parts: Parts) -> Boxed<laravel::Result<Vec<SearchResult>>>;
}

/// `SearchHandler` for closures of so many extractors, as the framework's own `Handler` is
/// written for each number of arguments.
macro_rules! search_handler {
    ($($kind:ident $name:ident),*) => {
        impl<F, Fut, $($kind,)*> SearchHandler<($($kind,)*)> for F
        where
            F: Fn($($kind),*) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<Vec<SearchResult>>> + Send + 'static,
            $($kind: Extract<InSearch> + 'static,)*
        {
            fn users() -> Vec<UserType> {
                let users: &[Option<UserType>] = &[$(<$kind as Extract<InSearch>>::user()),*];
                users.iter().flatten().copied().collect()
            }

            fn call(self: Arc<Self>, mut parts: Parts) -> Boxed<laravel::Result<Vec<SearchResult>>> {
                Box::pin(async move {
                    $(let $name = extract::<$kind, InSearch>(&mut parts).await?;)*
                    (*self)($($name),*).await
                })
            }
        }
    };
}

search_handler!(A1 a1);
search_handler!(A1 a1, A2 a2);
search_handler!(A1 a1, A2 a2, A3 a3);
search_handler!(A1 a1, A2 a2, A3 a3, A4 a4);
search_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5);
search_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6);
search_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7);
search_handler!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7, A8 a8);

/// A handler of [`Panel::search_using`](crate::Panel::search_using), its type forgotten.
#[derive(Clone)]
pub(crate) struct Source {
    /// The types of user its contexts are written for, which the panel checks at start.
    pub users: Vec<UserType>,
    pub run: Arc<dyn Fn(Parts) -> Boxed<laravel::Result<Vec<SearchResult>>> + Send + Sync>,
}

impl Source {
    pub(crate) fn of<F: SearchHandler<Args>, Args>(handler: F) -> Self {
        let handler = Arc::new(handler);
        Self {
            users: F::users(),
            run: Arc::new(move |parts| handler.clone().call(parts)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SearchTerm;

    #[test]
    fn a_term_is_trimmed_cut_and_free_of_control_characters() {
        assert_eq!(&*SearchTerm::typed("  rope  "), "rope");
        assert_eq!(&*SearchTerm::typed("ro\0pe\n"), "ro pe");
        assert_eq!(SearchTerm::typed(&"a".repeat(1000)).len(), 200);
        for short in ["", "   ", " a ", "\0\0\0", "я"] {
            assert!(!SearchTerm::typed(short).is_enough(), "{short:?}");
        }
        assert!(SearchTerm::typed("яя").is_enough());
    }
}

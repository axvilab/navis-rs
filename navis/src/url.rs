//! The addresses of the panel's screens, built from types: a resource's list, its create page, a
//! record's page and form, and a page of your own. A renamed resource or page, or a record of
//! another model, doesn't compile, and the panel's path is put in front once.
//!
//! ```ignore
//! use navis::url;
//!
//! Button::link("All orders", url::list::<Orders>())     // /admin/orders
//! Button::link("Reports", url::page::<reports>())        // /admin/reports
//! Button::link("Pack it", url::record_page::<packing>(&order))  // /admin/orders/7/packing
//! Done::redirect(url::record::<Orders>(&order))          // /admin/orders/7
//! ```
//!
//! Each gives a [`PanelAddress`], which every `link(..)` and `Done::redirect(..)` takes as it
//! takes a `String`. A link outside the panel stays a string.

use std::any::TypeId;
use std::fmt;
use std::sync::OnceLock;

use crate::Resource;
use crate::table::list::{encode_segment, key_of, view_url};

/// The panel's path, such as `/admin`, empty at the root: the first panel's, set as it starts.
static PATH: OnceLock<String> = OnceLock::new();

/// The resources whose records have no page of their own, which [`record`] leads to the form of.
static WITHOUT_VIEW: OnceLock<Vec<TypeId>> = OnceLock::new();

/// The address of one of the panel's screens, such as `/admin/orders/7`. A link takes it as it
/// takes a `String`; `to_string()` or `String::from(..)` gives the text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[must_use]
pub struct PanelAddress {
    text: String,
    /// Built before the panel started, such as in `Panel::menu(..)`: `text` is the part after the
    /// panel's path, which only the panel can put in front.
    early: bool,
}

impl PanelAddress {
    /// The address in the panel of `rest`, a path that starts with `/`; `/` alone is the panel's
    /// own address.
    fn of(rest: &str) -> Self {
        match PATH.get() {
            Some(path) => Self {
                text: under(path, rest),
                early: false,
            },
            None => Self {
                text: rest.to_owned(),
                early: true,
            },
        }
    }

    /// The address changed by `change`.
    fn map(self, change: impl FnOnce(&str) -> String) -> Self {
        Self {
            text: change(&self.text),
            ..self
        }
    }

    /// The address as text, in the panel at `path` when it was built before any panel started.
    pub(crate) fn started(&self, path: &str) -> String {
        if self.early {
            under(path, &self.text)
        } else {
            self.text.clone()
        }
    }

    /// The address as text.
    ///
    /// # Panics
    ///
    /// When it was built before the panel started: only `Panel::menu` and `Panel::user_menu` take
    /// such an address.
    #[must_use]
    pub fn as_str(&self) -> &str {
        assert!(
            !self.early,
            "Navis: `navis::url` before the panel started; build addresses in a request or in a resource's screens"
        );
        &self.text
    }
}

/// `rest`, a path that starts with `/`, in the panel at `path`: `/admin/orders`, and `/admin` for
/// `/` alone, or `/` for a panel at the root.
fn under(path: &str, rest: &str) -> String {
    match rest {
        "/" if !path.is_empty() => path.to_owned(),
        _ => format!("{path}{rest}"),
    }
}

/// `url` as a link leads there: an address without a scheme, such as one of the panel's, or a web
/// page, an email or a phone number. `None` for any other scheme: an address kept in a record
/// may be anything its author typed, `javascript:` too.
pub(crate) fn link_address(url: String) -> Option<String> {
    // As a browser reads it: no spaces or control characters before it, no line breaks in it.
    let read: String = url
        .trim_start_matches(|c: char| c.is_ascii_control() || c == ' ')
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let scheme = read
        .split_once(':')
        .map(|(scheme, _)| scheme)
        .filter(|scheme| !scheme.contains(['/', '?', '#']));
    let safe = scheme.is_none_or(|scheme| {
        ["http", "https", "mailto", "tel"]
            .iter()
            .any(|known| scheme.eq_ignore_ascii_case(known))
    });
    if !safe {
        tracing::debug!("Navis: a link to {url:?} is left out: it leads to no web page, email or phone number");
    }
    safe.then_some(url)
}

impl fmt::Display for PanelAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<PanelAddress> for String {
    fn from(address: PanelAddress) -> Self {
        address.as_str().to_owned()
    }
}

impl AsRef<str> for PanelAddress {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// The list of the resource `R`: `url::list::<Orders>()`, `/admin/orders`.
pub fn list<R: Resource>() -> PanelAddress {
    PanelAddress::of(&format!("/{}", slug::<R>()))
}

/// The page that creates a record of `R`: `/admin/orders/create`.
pub fn create<R: Resource>() -> PanelAddress {
    PanelAddress::of(&format!("/{}/create", slug::<R>()))
}

/// The record's own page, `/admin/orders/7`, or its form when `R` has no such page
/// (`without_view()`).
pub fn record<R: Resource>(record: &R::Model) -> PanelAddress {
    let viewless = WITHOUT_VIEW.get().is_some_and(|ids| ids.contains(&TypeId::of::<R>()));
    let key = key_of(record);
    // `view_url` leaves out a key spelt as one of the resource's own pages.
    list::<R>().map(|list| {
        view_url(list, &key)
            .filter(|_| !viewless)
            .unwrap_or_else(|| format!("{list}/{}/edit", encode_segment(&key)))
    })
}

/// The record's form: `/admin/orders/7/edit`.
pub fn edit<R: Resource>(record: &R::Model) -> PanelAddress {
    PanelAddress::of(&format!("/{}/{}/edit", slug::<R>(), encode_segment(&key_of(record))))
}

/// The form for a new record of `R` filled from `record`, a copy of it:
/// `/admin/posts/create?replicate=7`. It opens where the user may create a record and see this
/// one (the policy's `create` and `view`); saving it creates a record like any other.
/// [`except`](CopyAddress::except) leaves columns out of the copy.
pub fn replicate<R: Resource>(record: &R::Model) -> CopyAddress<R> {
    CopyAddress {
        key: key_of(record),
        except: Vec::new(),
        resource: std::marker::PhantomData,
    }
}

/// The address of a copy of a record of `R`: [`replicate`]. A link takes it as it takes a
/// `String`.
#[must_use]
pub struct CopyAddress<R> {
    key: String,
    except: Vec<&'static str>,
    resource: std::marker::PhantomData<fn() -> R>,
}

impl<R: Resource> CopyAddress<R> {
    /// Leaves these columns out of the copy: their fields start as in the form for a new record.
    /// The framework's word and shape: columns of one type as an array, of several as a tuple.
    ///
    /// ```ignore
    /// url::replicate::<Posts>(&post).except((Post::slug, Post::published_at))
    /// ```
    pub fn except(mut self, columns: impl laravel::model::Columns<R::Model>) -> Self {
        self.except.extend(columns.names());
        self
    }
}

impl<R: Resource> From<CopyAddress<R>> for PanelAddress {
    fn from(copy: CopyAddress<R>) -> Self {
        let mut query = form_urlencoded::Serializer::new(String::new());
        query.append_pair("replicate", &copy.key);
        if !copy.except.is_empty() {
            query.append_pair("except", &copy.except.join(","));
        }
        create::<R>().map(|create| format!("{create}?{}", query.finish()))
    }
}

impl<R: Resource> From<CopyAddress<R>> for String {
    fn from(copy: CopyAddress<R>) -> Self {
        PanelAddress::from(copy).into()
    }
}

/// A page of your own, of the panel or of a resource: `url::page::<reports>()`, the page
/// `#[navis::page] async fn reports(..)`, at `/admin/reports`. The dashboard's,
/// `#[navis::page(dashboard)]`, is the panel's own address, `/admin`.
pub fn page<P: PageRoute>() -> PanelAddress {
    match P::RESOURCE {
        Some(resource) => PanelAddress::of(&format!("/{resource}/{}", P::SLUG)),
        None => PanelAddress::of(&format!("/{}", P::SLUG)),
    }
}

/// The page of one record that you wrote: `url::record_page::<packing>(&order)`, the page
/// `#[navis::page(resource = Orders)] async fn packing(cx: RecordContext<User, Order>)`, at
/// `/admin/orders/7/packing`.
pub fn record_page<P: RecordPageRoute>(record: &<P::Resource as Resource>::Model) -> PanelAddress {
    PanelAddress::of(&format!(
        "/{}/{}/{}",
        slug::<P::Resource>(),
        encode_segment(&key_of(record)),
        P::SLUG
    ))
}

/// A page of your own whose address ends in a key, which it takes as the framework's `Params`:
/// `url::page_for::<trace>(id)`, the page `#[navis::page] async fn trace(cx: PageContext<User>,
/// Params(id): Params<String>)`, at `/admin/trace/4bf92f35`.
pub fn page_for<P: KeyPageRoute>(key: impl Into<P::Key>) -> PanelAddress {
    PanelAddress::of(&format!("/{}/{}", P::SLUG, encode_segment(&key.into().to_string())))
}

/// A page of your own that isn't about one record, as `#[navis::page]` marks it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a page with an address of its own",
    label = "a page of one record or with a key, or not a page",
    note = "`url::page::<P>()` takes the name of an `async fn` marked `#[navis::page]`; a page that takes a `RecordContext` is about one record: `url::record_page::<{Self}>(&record)`, and one that takes `Params` has a key: `url::page_for::<{Self}>(key)`"
)]
pub trait PageRoute {
    /// The page's part of the address.
    #[doc(hidden)]
    const SLUG: &'static str;
    /// The address of its resource, for a resource's page.
    #[doc(hidden)]
    const RESOURCE: Option<&'static str>;
}

/// A page of your own whose address ends in a key, as `#[navis::page]` marks one that takes the
/// framework's `Params<T>`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a page with a key in its address",
    label = "a page that takes no `Params`, or not a page",
    note = "`url::page_for::<P>(key)` takes the name of an `async fn` marked `#[navis::page]` that takes `Params<T>`; a page without one: `url::page::<{Self}>()`"
)]
pub trait KeyPageRoute {
    /// The page's part of the address.
    #[doc(hidden)]
    const SLUG: &'static str;
    /// What its `Params` hold.
    #[doc(hidden)]
    type Key: fmt::Display;
}

/// A page of your own about one record, as `#[navis::page(resource = ..)]` marks one that takes
/// a `RecordContext`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a page of one record",
    label = "not a page that takes a `RecordContext`",
    note = "`url::record_page::<P>(&record)` takes the name of an `async fn` marked `#[navis::page(resource = ..)]` that takes a `RecordContext`; a page without a record: `url::page::<{Self}>()`"
)]
pub trait RecordPageRoute {
    /// The page's part of the address.
    #[doc(hidden)]
    const SLUG: &'static str;
    /// The resource whose records it shows.
    #[doc(hidden)]
    type Resource: Resource;
}

/// The part of the address that names `R`: `#[navis::resource]` always writes its `SLUG`.
pub(crate) fn slug<R: Resource>() -> &'static str {
    R::SLUG.unwrap_or_default()
}

/// Keeps the panel's path for the addresses, before anything that may build one. A second panel
/// at another path doesn't change it.
pub(crate) fn start(path: &str) {
    let first = PATH.get_or_init(|| path.to_owned());
    if first != path {
        tracing::warn!(
            "Navis: a second panel at `{path}`; `navis::url` builds addresses in the first one's, `{first}`"
        );
    }
}

/// Keeps which resources have no record pages, once they are built.
pub(crate) fn without_view(resources: Vec<TypeId>) {
    let _ = WITHOUT_VIEW.set(resources);
}

#[cfg(test)]
mod tests {
    use super::link_address;

    #[test]
    fn a_link_leads_to_a_page_an_email_or_a_phone_number() {
        for url in [
            "/admin/orders?page=2",
            "orders/5",
            "?tab=a:b",
            "#notes",
            "//cdn.example/x",
            "https://example.com/a:b",
            "HTTP://example.com",
            "mailto:olena@example.com",
            "tel:+380441234567",
            "/a:b",
            "",
        ] {
            assert_eq!(link_address(url.to_owned()).as_deref(), Some(url));
        }
        for url in [
            "javascript:alert(1)",
            "JavaScript:alert(1)",
            " javascript:alert(1)",
            "\u{1}javascript:alert(1)",
            "java\tscript:alert(1)",
            "javascript\n:alert(1)",
            "data:text/html,x",
            "vbscript:x",
            "file:///etc/passwd",
        ] {
            assert_eq!(link_address(url.to_owned()), None, "{url:?}");
        }
    }
}

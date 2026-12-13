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
use crate::table::list::{encode_segment, key_of};

/// The panel's path, such as `/admin`, empty at the root: the first panel's, set as it starts.
static PATH: OnceLock<String> = OnceLock::new();

/// The resources whose records have no page of their own, which [`record`] leads to the form of.
static WITHOUT_VIEW: OnceLock<Vec<TypeId>> = OnceLock::new();

/// The address of one of the panel's screens, such as `/admin/orders/7`. A link takes it as it
/// takes a `String`; `to_string()` or `String::from(..)` gives the text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[must_use]
pub struct PanelAddress(String);

impl PanelAddress {
    /// The address in the panel of `rest`, a path that starts with `/`.
    fn of(rest: &str) -> Self {
        let Some(path) = PATH.get() else {
            panic!(
                "Navis: `navis::url` before the panel started; build addresses in a request or in a resource's screens"
            );
        };
        Self(format!("{path}{rest}"))
    }

    /// The address as text.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for PanelAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<PanelAddress> for String {
    fn from(address: PanelAddress) -> Self {
        address.0
    }
}

impl AsRef<str> for PanelAddress {
    fn as_ref(&self) -> &str {
        &self.0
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
    let key = key_of(record);
    // A key spelt as one of the resource's own pages can't have a page of its own.
    let viewless = WITHOUT_VIEW.get().is_some_and(|ids| ids.contains(&TypeId::of::<R>()));
    if viewless || matches!(key.as_str(), "create" | "export") {
        return edit::<R>(record);
    }
    PanelAddress::of(&format!("/{}/{}", slug::<R>(), encode_segment(&key)))
}

/// The record's form: `/admin/orders/7/edit`.
pub fn edit<R: Resource>(record: &R::Model) -> PanelAddress {
    PanelAddress::of(&format!("/{}/{}/edit", slug::<R>(), encode_segment(&key_of(record))))
}

/// A page of your own, of the panel or of a resource: `url::page::<reports>()`, the page
/// `#[navis::page] async fn reports(..)`, at `/admin/reports`.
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

/// A page of your own that isn't about one record, as `#[navis::page]` marks it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a page with an address of its own",
    label = "not a page of the panel, or a page of one record",
    note = "`url::page::<P>()` takes the name of an `async fn` marked `#[navis::page]`; a page that takes a `RecordContext` is about one record: `url::record_page::<{Self}>(&record)`"
)]
pub trait PageRoute {
    /// The page's part of the address.
    #[doc(hidden)]
    const SLUG: &'static str;
    /// The address of its resource, for a resource's page.
    #[doc(hidden)]
    const RESOURCE: Option<&'static str>;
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
fn slug<R: Resource>() -> &'static str {
    R::SLUG.unwrap_or_default()
}

/// Keeps the panel's path for the addresses, before anything that may build one. A second panel
/// at another path doesn't change it.
pub(crate) fn start(path: &str) {
    if PATH.get_or_init(|| path.to_owned()) != path {
        tracing::warn!(
            "Navis: a second panel at `{path}`; `navis::url` builds addresses in the first one's, `{}`",
            PATH.get().map_or("", String::as_str)
        );
    }
}

/// Keeps which resources have no record pages, once they are built.
pub(crate) fn without_view(resources: Vec<TypeId>) {
    let _ = WITHOUT_VIEW.set(resources);
}

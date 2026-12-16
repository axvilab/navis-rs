//! Pages of a record for resources of any model: a plugin's history or notes of an order, a
//! product and whatever else the application has.

use std::any::{Any, TypeId};
use std::sync::Arc;

use laravel::axum::http::request::Parts;

use crate::page::{ErasedPage, PageContext, PageRegistration};
use crate::resource::{Resource, short_name};
use crate::state::{Extract, InLive, InPageForm, InRecordPage};
use crate::user::PanelUser;

/// A record whatever its model: what a page for records of many resources is about.
///
/// ```ignore
/// #[navis::page(plugin)]
/// async fn history<U: PanelUser>(cx: PageContext<U>, record: AnyRecord) -> navis::Result<Page> {
///     let changes = Change::query()
///         .filter(Change::subject_type.eq(record.morph_name()))
///         .filter(Change::subject_id.eq(record.key()))
///         .get()
///         .await?;
///     ..
/// }
/// ```
///
/// It is read in the resource's scope and allowed by its policy's `view`, as every record's page
/// is. A form's handler and a live block on such a page take it too.
#[derive(Clone)]
pub struct AnyRecord {
    pub(crate) resource: String,
    pub(crate) key: String,
    pub(crate) title: String,
    pub(crate) morph: &'static str,
    pub(crate) record: Arc<dyn Any + Send + Sync>,
}

impl AnyRecord {
    /// Its resource's part of the address: `orders`.
    #[must_use]
    pub fn resource(&self) -> &str {
        &self.resource
    }

    /// Its key, as text: `7`.
    #[must_use]
    pub fn key(&self) -> &str {
        &self.key
    }

    /// What its resource calls it.
    #[must_use]
    pub fn title(&self) -> &str {
        &self.title
    }

    /// What a polymorphic relation's type column names its model: `order`.
    #[must_use]
    pub const fn morph_name(&self) -> &'static str {
        self.morph
    }

    /// The record itself, when it is an `M`: `record.downcast::<Order>()`.
    #[must_use]
    pub fn downcast<M: 'static>(&self) -> Option<&M> {
        self.record.downcast_ref()
    }
}

/// Which resources' records get a plugin's page: [`Extension::record_page`](crate::Extension::record_page).
#[derive(Clone, Debug)]
#[must_use]
pub struct Records(Which);

#[derive(Clone, Debug)]
enum Which {
    Every,
    /// Each resource, and its whole path for a message.
    Of(Vec<(TypeId, &'static str)>),
}

impl Records {
    /// Every resource the panel has.
    pub const fn every() -> Self {
        Self(Which::Every)
    }

    /// The records of `R`: `Records::of::<Orders>().and::<Products>()`.
    pub fn of<R: Resource>() -> Self {
        Self(Which::Of(Vec::new())).and::<R>()
    }

    /// The records of `R` too.
    pub fn and<R: Resource>(mut self) -> Self {
        if let Which::Of(resources) = &mut self.0
            && !resources.iter().any(|(named, _)| *named == TypeId::of::<R>())
        {
            resources.push((TypeId::of::<R>(), std::any::type_name::<R>()));
        }
        self
    }

    /// The addresses of these among `resources`, each a resource's type and its address.
    ///
    /// # Panics
    ///
    /// At start, when the panel doesn't have one of them.
    fn among<'a>(&self, resources: &'a [(TypeId, String)], page: &AddedRecordPage) -> Vec<&'a str> {
        match &self.0 {
            Which::Every => resources.iter().map(|(_, slug)| slug.as_str()).collect(),
            Which::Of(named) => named
                .iter()
                .map(|(id, name)| {
                    let found = resources.iter().find(|(resource, _)| resource == id);
                    let Some((_, slug)) = found else {
                        panic!(
                            "Navis: the plugin `{}` adds the page `{}` to the records of `{}`, which this panel doesn't have",
                            page.plugin,
                            page.page.name,
                            short_name(name)
                        );
                    };
                    slug.as_str()
                })
                .collect(),
        }
    }
}

/// A page written with `#[navis::page]` that takes an [`AnyRecord`], for a panel of users of type
/// `U`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a page for records of any resource in a panel whose users are `{U}`",
    label = "doesn't take an `AnyRecord`",
    note = "such a page is an `async fn` marked `#[navis::page]` that takes a `PageContext` of the panel's own type of user and an `AnyRecord`; any other page is added with `.page::<{Self}>()`"
)]
pub trait RecordPage<U> {
    #[doc(hidden)]
    const REGISTRATION: &'static PageRegistration;
}

/// A page a plugin adds to the records of some resources.
pub(crate) struct AddedRecordPage {
    pub plugin: &'static str,
    pub page: &'static PageRegistration,
    pub on: Records,
}

/// Adds the plugins' pages of records to `pages`, the resources' own.
///
/// # Panics
///
/// At start, when one is for a resource the panel doesn't have, or takes the address of another
/// page of the resource.
pub(crate) fn add_to(
    pages: &mut crate::page::ResourcePages,
    added: &[AddedRecordPage],
    resources: &[(TypeId, String)],
) {
    for one in added {
        for slug in one.on.among(resources, one) {
            let before = pages.insert((slug.to_owned(), one.page.slug.to_owned()), one.page);
            assert!(
                before.is_none(),
                "Navis: the plugin `{}` adds a page at `{}` to the records of `{slug}`, which has a page there already; \
                 give that one another `slug`, or leave `{slug}` out of the plugin's resources",
                one.plugin,
                one.page.slug
            );
        }
    }
}

/// Asks such a page's `allowed`, `fn(cx: &PageContext<User>, record: &AnyRecord) -> bool`; what
/// `#[navis::page]` writes.
#[doc(hidden)]
pub fn any_record_allowed<U: PanelUser>(
    allowed: impl Fn(&PageContext<U>, &AnyRecord) -> bool,
    cx: &ErasedPage,
    record: &dyn Any,
) -> bool {
    record
        .downcast_ref::<AnyRecord>()
        .is_some_and(|record| cx.clone().typed::<U>().is_ok_and(|cx| allowed(&cx, record)))
}

macro_rules! takes_any_record {
    ($($state:ty),*) => {
        $(
            #[diagnostic::do_not_recommend]
            impl Extract<$state> for AnyRecord {
                fn takes_record() -> bool {
                    true
                }

                async fn extract(parts: &mut Parts) -> laravel::Result<Self> {
                    ErasedPage::of(parts)?.take_record()
                }
            }
        )*
    };
}

// The page itself, and on it a form's handler and a live block's.
takes_any_record!(InRecordPage<AnyRecord>, InPageForm, InLive);

//! Resources: a model's screens in the panel.
//!
//! ```ignore
//! pub struct Products;
//!
//! #[navis::resource]
//! impl Resource for Products {
//!     type Model = Product;
//! }
//! ```
//!
//! That is a working table of products in the menu. Everything else is an override in the same
//! `impl`.

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};

use laravel::db::Builder;
use laravel::http::Request;
use laravel::model::Model;
use serde::Serialize;

use crate::Icon;
use crate::table::Table;
use crate::table::list::{self, Facts, ListState, Shape, TableView, ViewContext};

/// A model's screens in the panel. Implement it on a unit struct, with `#[navis::resource]` on
/// the `impl`.
pub trait Resource: Send + Sync + 'static {
    /// The model the resource shows.
    type Model: Model + Serialize + Send + Sync;

    /// The name of one record, such as "Product". The model's name in words by default.
    const LABEL: Option<&'static str> = None;

    /// The name of many records, such as "Products", shown in the menu and as the table's title.
    /// The resource's name in words by default.
    const PLURAL_LABEL: Option<&'static str> = None;

    /// The part of the address after the panel's path, such as `products`. The resource's name
    /// in lower case with dashes by default.
    const SLUG: Option<&'static str> = None;

    /// The icon in the menu.
    const ICON: Icon = Icon::Table;

    /// The heading of the menu group the resource sits in. Without one it sits at the top.
    const GROUP: Option<&'static str> = None;

    /// The table. It arrives generated from the model; return it changed.
    fn table(table: Table<Self::Model>) -> Table<Self::Model> {
        table
    }
}

/// The model's own queries, which `#[navis::resource]` writes for each resource.
#[doc(hidden)]
pub trait Queries: Resource {
    fn query() -> Builder<Self::Model>;
    fn find(key: <Self::Model as Model>::Key) -> impl Future<Output = laravel::Result<Option<Self::Model>>> + Send;
    fn delete(model: Self::Model) -> impl Future<Output = laravel::Result<()>> + Send;
    /// A record's key from the text it has in an address or a form.
    fn parse_key(text: &str) -> Option<<Self::Model as Model>::Key>;
}

/// Something a user does with a resource, as its policy is asked about it.
#[doc(hidden)]
pub enum Action<'a, M> {
    /// Seeing the resource at all: its place in the menu and its table.
    ViewAny,
    Create,
    Update(&'a M),
    Delete(&'a M),
}

/// Who may do what with a resource, which `#[navis::resource]` writes: the policy's answer when
/// the resource names one, else "yes" for everyone who may enter the panel.
#[doc(hidden)]
pub trait Access: Resource {
    const HAS_POLICY: bool;
    fn allows(request: &Request, action: Action<'_, Self::Model>)
    -> impl Future<Output = laravel::Result<bool>> + Send;
}

/// A resource added to the panel with `#[navis::resource]`.
#[doc(hidden)]
pub struct Registration {
    build: fn() -> Arc<dyn AnyResource>,
}

impl Registration {
    #[must_use]
    pub const fn of<R: Queries + Access>() -> Self {
        Self {
            build: || Arc::new(Handle::<R>::new()),
        }
    }
}

inventory::collect!(Registration);

/// What the panel shows of a resource outside its own screens.
#[derive(Clone, Debug)]
pub(crate) struct Info {
    pub slug: String,
    pub label: String,
    pub plural: String,
    pub icon: Icon,
    pub group: Option<&'static str>,
}

type Boxed<'a, T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send + 'a>>;

/// A resource of any model, as the panel's routes use it.
pub(crate) trait AnyResource: Send + Sync {
    fn info(&self) -> &Info;

    /// Whether the resource names a policy.
    fn has_policy(&self) -> bool;

    /// Whether the user of `request` may see the resource.
    fn may_view<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool>;

    /// The table at the state the address asks for, with what the user may do to each row.
    fn list<'a>(&'a self, request: &'a Request, state: &'a ListState, cx: &'a ViewContext<'a>) -> Boxed<'a, TableView>;

    /// Deletes the records with these keys that exist and that the user may delete.
    fn delete<'a>(&'a self, request: &'a Request, keys: &'a [String]) -> Boxed<'a, Deleted>;
}

/// What a delete did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Deleted {
    pub deleted: u64,
    /// Records the user may not delete, which were left alone.
    pub refused: u64,
}

/// Every resource of the application, by slug.
///
/// # Panics
///
/// When two resources have the same slug.
pub(crate) fn all() -> BTreeMap<String, Arc<dyn AnyResource>> {
    let mut resources = BTreeMap::new();
    for registration in inventory::iter::<Registration> {
        let resource = (registration.build)();
        let slug = resource.info().slug.clone();
        assert!(
            resources.insert(slug.clone(), resource).is_none(),
            "Navis: two resources have the address `{slug}`; give one of them another `SLUG`"
        );
    }
    resources
}

/// One resource with its definitions, built once.
struct Handle<R: Queries + Access> {
    info: Info,
    table: Table<R::Model>,
    /// What the first row seen told about the columns.
    facts: OnceLock<Facts>,
}

impl<R: Queries + Access> Handle<R> {
    fn new() -> Self {
        let name = short_name(std::any::type_name::<R>());
        Self {
            info: Info {
                slug: R::SLUG.map_or_else(|| words(name).to_lowercase().replace(' ', "-"), str::to_owned),
                label: R::LABEL.map_or_else(|| words(<R::Model as Model>::META.name), str::to_owned),
                plural: R::PLURAL_LABEL.map_or_else(|| words(name), str::to_owned),
                icon: R::ICON,
                group: R::GROUP,
            },
            table: R::table(Table::generated()),
            facts: OnceLock::new(),
        }
    }

    /// What is known about the columns, asking the table for one row the first time.
    async fn facts(&self) -> laravel::Result<Option<&Facts>> {
        if self.facts.get().is_none()
            && let Some(row) = R::query().first().await?
        {
            // Another request may have got here first; either answer is the same.
            let _ = self.facts.set(Facts::learn(&row));
        }
        Ok(self.facts.get())
    }
}

impl<R: Queries + Access> AnyResource for Handle<R> {
    fn info(&self) -> &Info {
        &self.info
    }

    fn has_policy(&self) -> bool {
        R::HAS_POLICY
    }

    fn may_view<'a>(&'a self, request: &'a Request) -> Boxed<'a, bool> {
        Box::pin(R::allows(request, Action::ViewAny))
    }

    fn list<'a>(&'a self, request: &'a Request, state: &'a ListState, cx: &'a ViewContext<'a>) -> Boxed<'a, TableView> {
        Box::pin(async move {
            let shape = Shape::new(&self.table, self.facts().await?);
            let page = list::load::<R>(&shape, state).await?;
            let mut deletable = Vec::with_capacity(page.rows.len());
            for row in &page.rows {
                deletable.push(R::allows(request, Action::Delete(row)).await?);
            }
            Ok(list::view(&shape, &page, &deletable, state, cx))
        })
    }

    fn delete<'a>(&'a self, request: &'a Request, keys: &'a [String]) -> Boxed<'a, Deleted> {
        Box::pin(async move {
            let mut done = Deleted::default();
            for key in keys {
                // A key that isn't one, or a record already gone, is nothing to delete.
                let Some(key) = R::parse_key(key) else { continue };
                let Some(record) = R::find(key).await? else { continue };
                if R::allows(request, Action::Delete(&record)).await? {
                    R::delete(record).await?;
                    done.deleted += 1;
                } else {
                    done.refused += 1;
                }
            }
            Ok(done)
        })
    }
}

/// The last part of a type's path: `app::admin::OrderItems` is `OrderItems`.
fn short_name(path: &'static str) -> &'static str {
    path.rsplit("::").next().unwrap_or(path)
}

/// A name in code as words: `OrderItems` and `order_items` are both "Order items".
pub(crate) fn words(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for ch in name.chars() {
        if ch == '_' {
            out.push(' ');
        } else if ch.is_uppercase() && !out.is_empty() {
            out.push(' ');
            out.extend(ch.to_lowercase());
        } else if out.is_empty() {
            out.extend(ch.to_uppercase());
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{short_name, words};

    #[test]
    fn names_in_code_become_words() {
        assert_eq!(words("OrderItems"), "Order items");
        assert_eq!(words("price_cents"), "Price cents");
        assert_eq!(words("id"), "Id");
        assert_eq!(short_name("app::admin::OrderItems"), "OrderItems");
    }
}

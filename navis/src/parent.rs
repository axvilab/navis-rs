//! What a handler may take besides its context: the record whose related list its screen was
//! opened from, [`Parent`], and the record a copy starts from, [`Original`].
//!
//! ```ignore
//! // A new order from a customer's list of orders takes the customer's currency.
//! async fn store(cx: PageContext<User>, customer: Option<Parent<Customer>>, input: &StoreOrder, create: CreateBuilder<Order>)
//!     -> navis::Result<Order> {
//!     match customer {
//!         Some(customer) => create.set(Order::currency, customer.currency.clone()).await,
//!         None => create.await,
//!     }
//! }
//! ```
//!
//! The panel reads the parent only for a handler that takes one, once, through the parent's
//! resource: its `fn query` and its policy, as opening the parent's own page does. A `via` that
//! names a record the user can't see, or a list the handler's record isn't in, is a 404, never a
//! parent quietly missing.

use std::any::{Any, TypeId};
use std::collections::BTreeMap;
use std::sync::Arc;

use laravel::axum::http::request::Parts;
use laravel::model::Model;

use crate::relation::ListOf;
use crate::resource::{AnyResource, Info, short_name};
use crate::state::{Extract, InBulkAction, InCreate, InDestroy, InEdit, InFieldAction, InRowAction, InStore, InUpdate};

/// The record whose related list the handler's screen was opened from, such as the customer of
/// the "Orders" list a new order is created from: `customer: Parent<Customer>`. Read through the
/// parent's resource, its `fn query` and its policy; the handler's own record, when it has one,
/// is in that list.
///
/// A handler that takes `Parent<Customer>` answers 404 when it wasn't opened from a list of a
/// customer's; `Option<Parent<Customer>>` is `None` then. It fits a resource's `create`, `store`,
/// `edit`, `update` and `destroy`, and an action's closure; a page, `allowed` and `fn query`
/// answer the same wherever they are opened from, so they don't take it.
pub struct Parent<P> {
    record: P,
    /// The parent's relation the list shows: the type of its method, `Customer::orders`.
    relation: TypeId,
}

impl<P> Parent<P> {
    /// The parent record.
    pub fn record(&self) -> &P {
        &self.record
    }

    /// The parent record itself.
    pub fn into_record(self) -> P {
        self.record
    }
}

impl<P: Model> Parent<P> {
    /// Whether the screen was opened from the parent's list of this relation, the one
    /// `fn relations` names with `.list(Customer::orders)`: `customer.lists(Customer::orders)`,
    /// for a model listed under its parent twice. Not the model's own `is(&other)`, which compares
    /// two records.
    pub fn lists<X: ListOf<P, K> + 'static, K>(&self, relation: X) -> bool {
        let _ = relation;
        self.relation == TypeId::of::<X>()
    }
}

impl<P> std::ops::Deref for Parent<P> {
    type Target = P;

    fn deref(&self) -> &P {
        &self.record
    }
}

/// The original a copy starts from, for a resource's `create` and `store` when the form for a new
/// record was opened as a copy, by [`Action::replicate`](crate::Action::replicate) or the address
/// [`url::replicate`](crate::url::replicate) gives: read through the resource's `fn query`, and
/// allowed as the copy itself is. `Option<Original<Product>>` is `None`
/// for a form that copies nothing; `Original<Product>` answers 404 then.
pub struct Original<M> {
    record: M,
}

impl<M> Original<M> {
    /// The record copied.
    pub fn record(&self) -> &M {
        &self.record
    }

    /// The record copied, itself.
    pub fn into_record(self) -> M {
        self.record
    }
}

impl<M> std::ops::Deref for Original<M> {
    type Target = M;

    fn deref(&self) -> &M {
        &self.record
    }
}

/// The parent the panel read for a request opened from a related list, its model forgotten.
#[derive(Clone)]
pub(crate) struct FoundParent {
    pub(crate) record: Arc<dyn Any + Send + Sync>,
    /// The name of the parent's model.
    pub(crate) model_name: &'static str,
    pub(crate) relation: TypeId,
}

impl FoundParent {
    /// The parent as a `Parent<P>`: `None` when it is another model's record.
    fn as_parent<P: Model>(&self) -> Option<Parent<P>> {
        let record = self.record.downcast_ref::<P>()?.clone();
        Some(Parent {
            record,
            relation: self.relation,
        })
    }
}

/// The record a copy starts from, its model forgotten.
#[derive(Clone)]
pub(crate) struct FoundOriginal(pub(crate) Arc<dyn Any + Send + Sync>);

/// What one argument of a handler takes from the request besides the context, which the panel
/// reads only for a handler that asks and checks at start.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub enum Need {
    /// `Parent<P>` or `Option<Parent<P>>`.
    Parent { model: TypeId, name: &'static str },
    /// `Original<M>` or `Option<Original<M>>`.
    Original,
}

impl Need {
    fn parent<P: 'static>() -> Self {
        Self::Parent {
            model: TypeId::of::<P>(),
            name: std::any::type_name::<P>(),
        }
    }
}

/// What a handler takes besides its context, as a route asks it: whether to read the parent,
/// and the record a copy starts from.
#[derive(Clone, Copy, Default)]
pub(crate) struct Takes {
    pub(crate) parent: bool,
    pub(crate) original: bool,
}

impl Takes {
    pub(crate) fn of<'a>(needs: impl IntoIterator<Item = &'a Need>) -> Self {
        needs.into_iter().fold(Self::default(), |takes, need| match need {
            Need::Parent { .. } => Self { parent: true, ..takes },
            Need::Original => Self {
                original: true,
                ..takes
            },
        })
    }
}

/// The parent the panel read into `parts`, as a `Parent<P>`.
///
/// # Errors
///
/// A 404 when there is none; an error naming both models when it is another model's record.
fn required<P: Model>(parts: &Parts) -> laravel::Result<Parent<P>> {
    let Some(found) = parts.extensions.get::<FoundParent>() else {
        return Err(laravel::abort(404));
    };
    found.as_parent::<P>().ok_or_else(|| {
        let name = short_name(std::any::type_name::<P>());
        laravel::Error::msg(format!(
            "Navis: a handler takes `Parent<{name}>`, but it was opened from a related list of a `{}`; take `Option<Parent<{name}>>` where its lists have parents of several models",
            short_name(found.model_name)
        ))
    })
}

/// The states whose handler may be opened from a related list: a resource's handlers and an
/// action's closure. An application can't implement the framework's extractor for `Parent` in
/// these states, neither being its own, so these impls don't overlap the states' own.
macro_rules! from_a_list {
    ($($state:ident),*) => {
        $(
            #[diagnostic::do_not_recommend]
            impl<P: Model, M: 'static> Extract<$state<M>> for Parent<P> {
                fn need() -> Option<Need> {
                    Some(Need::parent::<P>())
                }

                async fn extract(parts: &mut Parts) -> laravel::Result<Self> {
                    required::<P>(parts)
                }
            }

            #[diagnostic::do_not_recommend]
            impl<P: Model, M: 'static> Extract<$state<M>> for Option<Parent<P>> {
                fn need() -> Option<Need> {
                    Some(Need::parent::<P>())
                }

                async fn extract(parts: &mut Parts) -> laravel::Result<Self> {
                    Ok(parts.extensions.get::<FoundParent>().and_then(FoundParent::as_parent::<P>))
                }
            }
        )*
    };
}

from_a_list!(
    InCreate,
    InStore,
    InEdit,
    InUpdate,
    InDestroy,
    InRowAction,
    InBulkAction,
    InFieldAction
);

/// The states of the form for a new record and its save, the only ones a copy starts: the copy
/// is of the resource's own model, `M`.
macro_rules! from_an_original {
    ($($state:ident),*) => {
        $(
            #[diagnostic::do_not_recommend]
            impl<M: Model> Extract<$state<M>> for Original<M> {
                fn need() -> Option<Need> {
                    Some(Need::Original)
                }

                async fn extract(parts: &mut Parts) -> laravel::Result<Self> {
                    original::<M>(parts).ok_or_else(|| laravel::abort(404))
                }
            }

            #[diagnostic::do_not_recommend]
            impl<M: Model> Extract<$state<M>> for Option<Original<M>> {
                fn need() -> Option<Need> {
                    Some(Need::Original)
                }

                async fn extract(parts: &mut Parts) -> laravel::Result<Self> {
                    Ok(original::<M>(parts))
                }
            }
        )*
    };
}

from_an_original!(InCreate, InStore);

/// The record the panel read into `parts` as the one a copy starts from.
fn original<M: Model>(parts: &Parts) -> Option<Original<M>> {
    let FoundOriginal(record) = parts.extensions.get::<FoundOriginal>()?;
    let record = record.downcast_ref::<M>()?.clone();
    Some(Original { record })
}

/// Stops at start when `what`, a handler or an action's closure of `child`'s resource, takes
/// what it can never get: the parent of a list no resource of the panel shows, or a copy where
/// the resource creates nothing. Which relation a resource lists is in its `relations(..)`, a list
/// of names, so only the start can tell.
///
/// # Panics
///
/// When it does.
pub(crate) fn check(
    need: Need,
    what: &str,
    (child, creates): (&Info, bool),
    resources: &BTreeMap<String, Arc<dyn AnyResource>>,
) {
    match need {
        Need::Parent { model, name } => {
            let listed = resources.values().any(|parent| {
                parent.info().model == model
                    && parent
                        .lists()
                        .iter()
                        .any(|list| list.related == child.model && !list.card)
            });
            let name = short_name(name);
            assert!(
                listed,
                "Navis: {what} takes `Parent<{name}>`, but no resource of the panel lists `{}` under a `{name}`; \
                 list them in a related list of a `{name}`'s resource, or take no parent",
                child.plural
            );
        }
        Need::Original => assert!(
            creates,
            "Navis: {what} takes `Original<{}>`, but `{}` creates no records, so no form starts from a copy; \
             give it a `store` or an `input = ..`, or take no copy",
            short_name(child.model_name),
            child.plural
        ),
    }
}

/// What `#[navis::resource]` asks of each argument of a handler for [`Need`]: the extractor's own
/// answer when `T` is one in the state `S`, else none. The macro calls it as
/// `(&NeedProbe::<T, S>::new()).need()`, so an argument that isn't an extractor there falls to
/// the second impl here and is reported once, by its extraction, not twice.
#[doc(hidden)]
pub struct NeedProbe<T, S>(std::marker::PhantomData<fn() -> (T, S)>);

impl<T, S> NeedProbe<T, S> {
    #[allow(clippy::new_without_default, reason = "made by the macro only")]
    pub const fn new() -> Self {
        Self(std::marker::PhantomData)
    }
}

/// The extractor's answer.
#[doc(hidden)]
pub trait NeedOfExtractor {
    fn need(&self) -> Option<Need>;
}

impl<T: Extract<S>, S> NeedOfExtractor for NeedProbe<T, S> {
    fn need(&self) -> Option<Need> {
        T::need()
    }
}

/// Not an extractor: its extraction says so.
#[doc(hidden)]
pub trait NeedOfAnything {
    fn need(&self) -> Option<Need> {
        None
    }
}

impl<T, S> NeedOfAnything for &NeedProbe<T, S> {}

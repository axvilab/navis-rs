//! The item the chain of a record's cards and related lists is on, as a type: a list's option
//! exists only after a list, a many-to-many's only after a many-to-many's list, and a card takes
//! only what a card does.
//!
//! ```ignore
//! relations                                // Relations<Customer, NoItem>
//!     .card(Customer::last_purchase)       // Relations<Customer, OnCard<Order>>
//!     .read_only()                         // a card's or a list's
//!     .list(Customer::orders)              // Relations<Customer, OnList<Order>>
//!     .without_create()                    // a list's only
//!     .attachable()                        // a has-many's list only
//!     .list(Customer::groups)              // Relations<Customer, OnManyToManyList<Group, Membership>>
//!     .without_attach()                    // a many-to-many's list only
//!     .join_toggle(Membership::admin, |admin| joined!(Membership { admin }))
//! ```
//!
//! The states every container shares, [`NoItem`] and [`AfterSetting`], and the traits
//! [`Cursor`] and [`Complete`] are the panel's own; the items and the traits here are the
//! related lists'. A cursor is a zero-sized marker kept in `PhantomData`: it costs nothing when
//! the lists are defined and is gone before a request is served. An application never names one:
//! a resource's `fn relations` returns `Relations<Customer>` and `#[navis::resource]` adds
//! `impl Complete`, and a helper writes
//! `fn lists<C: Cursor>(r: Relations<Customer, C>) -> Relations<Customer, impl Complete>`.

use std::marker::PhantomData;

use crate::cursor::cursor;
pub use crate::cursor::{AfterSetting, Complete, Cursor, NoItem};

/// The list of a relation whose method returns a query of `N`: a has-many, a has-one or a
/// relation through others, `.list(Customer::orders)`.
pub struct OnList<N>(PhantomData<fn() -> N>);

/// The list of a many-to-many to `N` whose join row is `J` (`()` without one):
/// `.list(Collection::products)`.
pub struct OnManyToManyList<N, J>(PhantomData<fn() -> (N, J)>);

/// The card of the one record of `N` a belongs-to or a has-one leads to:
/// `.card(Order::customer)`.
pub struct OnCard<N>(PhantomData<fn() -> N>);

/// A state whose last item is a related list: what the list offers follows it.
#[diagnostic::on_unimplemented(
    message = "`.without_create()` and `.without_delete()` follow a related list, but here they follow `{Self}`",
    label = "needs `.list(..)` right before it",
    note = "a card shows one record and creates or deletes nothing, so only `.without_edit()` and `.read_only()` follow it; name the list first: `.list(Customer::orders).without_create()`"
)]
pub trait ListCursor: Cursor {}

/// A state whose last item is a related list or a card: both lead to their records' forms, and
/// both can be made to change nothing.
#[diagnostic::on_unimplemented(
    message = "`.without_edit()` and `.read_only()` follow a related list or a card, but here they follow `{Self}`",
    label = "needs `.list(..)` or `.card(..)` right before it",
    note = "name the list or the card first: `.card(Order::customer).without_edit()`; after a setting there is no list to change"
)]
pub trait OpensRecords: Cursor {}

/// A state whose last item is a many-to-many's list: what links and unlinks follows it.
#[diagnostic::on_unimplemented(
    message = "`.without_attach()` and `.without_detach()` follow a many-to-many's list, but here they follow `{Self}`",
    label = "needs a many-to-many's `.list(..)` right before it",
    note = "only a many-to-many's list attaches and detaches without being asked to: `.list(Collection::products).without_attach()`; a has-many's does after `.attachable()` and `.detachable()`"
)]
pub trait ManyToManyListCursor: Cursor {}

/// A state whose last item is the list of a relation whose records hold the key of their one
/// parent, a has-many's: what moves them between parents follows it.
#[diagnostic::on_unimplemented(
    message = "`.attachable()` and `.detachable()` follow a has-many's list, but here they follow `{Self}`",
    label = "needs a has-many's `.list(..)` right before it",
    note = "name the list first: `.list(Customer::orders).attachable().detachable()`; a many-to-many's list attaches and detaches already, unless it says `.without_attach()` or `.without_detach()`"
)]
pub trait HasManyListCursor: Cursor {}

/// A many-to-many's list whose join row is `J`: `.join_toggle(..)` switches a column of it. A
/// column of another join row doesn't compile: it isn't the type the list's relation declares.
#[diagnostic::on_unimplemented(
    message = "`.join_toggle(..)` switches a column of a many-to-many's join row, but here it follows `{Self}`",
    label = "needs a many-to-many's `.list(..)` right before it",
    note = "the join row is the one the model's relation declares, `BelongsToMany<Product, Placement>`, and the attribute names: `relations(products(join = Placement))`; name the list first: `.list(Collection::products).join_toggle(Placement::featured, |featured| joined!(Placement {{ featured }}))`"
)]
pub trait LinksThrough<J>: Cursor {}

cursor! {
    OnList<N>, N => AfterSetting;
    OnManyToManyList<N, J>, N, J => AfterSetting;
    OnCard<N>, N => AfterSetting;
}

#[diagnostic::do_not_recommend]
impl<N> ListCursor for OnList<N> {}
#[diagnostic::do_not_recommend]
impl<N, J> ListCursor for OnManyToManyList<N, J> {}

#[diagnostic::do_not_recommend]
impl<N> OpensRecords for OnList<N> {}
#[diagnostic::do_not_recommend]
impl<N, J> OpensRecords for OnManyToManyList<N, J> {}
#[diagnostic::do_not_recommend]
impl<N> OpensRecords for OnCard<N> {}

#[diagnostic::do_not_recommend]
impl<N> HasManyListCursor for OnList<N> {}

#[diagnostic::do_not_recommend]
impl<N, J> ManyToManyListCursor for OnManyToManyList<N, J> {}

#[diagnostic::do_not_recommend]
impl<N, J> LinksThrough<J> for OnManyToManyList<N, J> {}

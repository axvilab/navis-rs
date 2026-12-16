//! The item a form's chain is on, as a type: a field's option exists only after a field, an
//! option about a kind of value only after a field of that kind, and a section's only right
//! after the section.
//!
//! ```ignore
//! form                                     // Form<Product, NoItem>
//!     .columns(Columns::Two)               // the form's columns, before its first field
//!     .field(Product::price_cents)         // Form<Product, OnField<i64>>
//!     .money_minor(Currency::USD)          // a field of whole numbers only
//!     .section("Visibility")               // Form<Product, OnSection>
//!     .description("Who sees it.")         // the section's, right after it
//!     .field(Product::status)              // the section's first field
//! ```
//!
//! The states every container shares, [`NoItem`] and [`AfterSetting`], a section's
//! [`OnSection`], and the traits [`Cursor`], [`Complete`] and those about sections and columns
//! are the panel's own; the items and the traits here are the form's. A cursor is a zero-sized marker kept in `PhantomData`: it costs nothing when the
//! form is built and is gone before a request is served. An application never names one: a
//! resource's `fn form` returns `Form<Product>` and `#[navis::resource]` adds `impl Complete`,
//! and a helper writes `fn prices<C: Cursor>(f: Form<Order, C>) -> Form<Order, impl Complete>`.

use std::marker::PhantomData;

use crate::cursor::cursor;
pub use crate::cursor::{
    AfterSetting, Complete, Cursor, NoItem, NotSection, OnFieldset, OnSection, OnStep, OnTab, SectionCursor,
    StartsFieldset, StartsSection, StartsStep, StartsTab, TabCursor, TakesColumns, TakesDescription,
};

/// A field holding values of `T`: named by a column of the model, `Product::price_cents`, or by
/// a field of the input struct, `StoreProduct::photo`.
pub struct OnField<T>(PhantomData<fn() -> T>);

/// The field of a belongs-to, which picks one record of `N`: `.field(Order::customer)`.
pub struct OnBelongsToField<N>(PhantomData<fn() -> N>);

/// The field of a many-to-many in `sync(..)`, which picks records of `N`:
/// `.field(Product::collections)`.
pub struct OnManyToManyField<N>(PhantomData<fn() -> N>);

/// The field of a morph-to whose models the `#[morph]` enum `E` lists, which picks what the record
/// is and the record: `.field(Comment::commentable)`.
pub struct OnMorphField<E>(PhantomData<fn() -> E>);

/// A state whose last item is a field: the field's options follow it.
#[diagnostic::on_unimplemented(
    message = "a field's option follows its field, but here it follows `{Self}`",
    label = "needs a field right before it",
    note = "name the field first, `.field(Product::name).label(..)`; after `.section(..)`, `.block(..)` or a form's setting there is no field to change"
)]
pub trait FieldCursor: Cursor {
    /// The type of the field's values.
    type Value;
}

/// A field that picks related records of [`Related`](Self::Related): which of them it offers
/// and what it calls each follow it.
#[diagnostic::on_unimplemented(
    message = "`.options(..)`, `.options_for(..)` and `.record_title(..)` follow a relation's field, but here they follow `{Self}`",
    label = "needs a belongs-to's or a many-to-many's field right before it",
    note = "name the field by its relation, which the resource lists in `relations(..)`: `.field(Order::customer).options(..)`; a field named by the key column, `Order::customer_id`, picks too, but takes these options only through the relation"
)]
pub trait PickerCursor: FieldCursor {
    /// The model the relation leads to.
    type Related;
}

/// A belongs-to's field: a button that creates a related record, or one that changes the
/// picked one, follows it.
#[diagnostic::on_unimplemented(
    message = "`.creatable(..)` and `.editable(..)` follow a belongs-to's field, and `.row(..)` a has-many's, but here they follow `{Self}`",
    label = "needs a belongs-to's field, or for `.row(..)` a has-many's, right before it",
    note = "a belongs-to's field picks one record, which may be created or changed from it: `.field(Order::customer).creatable(true)`; a many-to-many's field picks several and has neither button",
    note = "`.row(..)` says what a row of a has-many in `rows(..)` shows: `.field(Order::lines).row(|line: RowForm<OrderLine, StoreLine>| ..)`"
)]
pub trait BelongsToCursor: PickerCursor {}

cursor! {
    OnField<T>, T => AfterSetting;
    OnBelongsToField<N>, N => AfterSetting;
    OnManyToManyField<N>, N => AfterSetting;
    OnMorphField<E>, E => AfterSetting;
}

#[diagnostic::do_not_recommend]
impl<T> FieldCursor for OnField<T> {
    type Value = T;
}
#[diagnostic::do_not_recommend]
impl<N> FieldCursor for OnBelongsToField<N> {
    type Value = N;
}
#[diagnostic::do_not_recommend]
impl<N> FieldCursor for OnManyToManyField<N> {
    type Value = Vec<N>;
}
#[diagnostic::do_not_recommend]
impl<E> FieldCursor for OnMorphField<E> {
    type Value = E;
}

#[diagnostic::do_not_recommend]
impl<N> PickerCursor for OnBelongsToField<N> {
    type Related = N;
}
#[diagnostic::do_not_recommend]
impl<N> PickerCursor for OnManyToManyField<N> {
    type Related = N;
}
// A relation whose method returns a query may be a has-many too: its type is a belongs-to's, so
// the form checks at start that the relation it names is a belongs-to (`FieldOf`).
#[diagnostic::do_not_recommend]
impl<N> BelongsToCursor for OnBelongsToField<N> {}

#[diagnostic::do_not_recommend]
impl<T> NotSection for OnField<T> {}
#[diagnostic::do_not_recommend]
impl<N> NotSection for OnBelongsToField<N> {}
#[diagnostic::do_not_recommend]
impl<N> NotSection for OnManyToManyField<N> {}
#[diagnostic::do_not_recommend]
impl<E> NotSection for OnMorphField<E> {}

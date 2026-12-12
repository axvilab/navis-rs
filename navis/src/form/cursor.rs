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
//! The states every container shares, [`NoItem`] and [`AfterSetting`], and the traits
//! [`Cursor`] and [`Complete`] are the panel's own; the items and the traits here are the
//! form's. A cursor is a zero-sized marker kept in `PhantomData`: it costs nothing when the
//! form is built and is gone before a request is served. An application never names one: a
//! resource's `fn form` returns `Form<Product>` and `#[navis::resource]` adds `impl Complete`,
//! and a helper writes `fn prices<C: Cursor>(f: Form<Order, C>) -> Form<Order, impl Complete>`.

use std::marker::PhantomData;

use crate::cursor::cursor;
pub use crate::cursor::{AfterSetting, Complete, Cursor, NoItem};

/// A field holding values of `T`: named by a column of the model, `Product::price_cents`, or by
/// a field of the input struct, `StoreProduct::photo`.
pub struct OnField<T>(PhantomData<fn() -> T>);

/// The field of a belongs-to, which picks one record of `N`: `.field(Order::customer)`.
pub struct OnBelongsToField<N>(PhantomData<fn() -> N>);

/// The field of a many-to-many in `sync(..)`, which picks records of `N`:
/// `.field(Product::collections)`.
pub struct OnManyToManyField<N>(PhantomData<fn() -> N>);

/// A section just started, waiting for its first field: `.section("Visibility")`.
pub struct OnSection;

/// The value of a field named by its text, with the deprecated `.field_named("note")`: its type
/// isn't known, so the options about text and numbers compile after it and are checked at start
/// against the input struct's field. `#[derive(navis::Fields)]` names a field with its type:
/// `.field(Restock::note)`.
pub struct Unchecked;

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
    message = "`.options(..)` and `.record_title(..)` follow a relation's field, but here they follow `{Self}`",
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
    message = "`.creatable(..)` and `.editable(..)` follow a belongs-to's field, but here they follow `{Self}`",
    label = "needs a belongs-to's field right before it",
    note = "a belongs-to's field picks one record, which may be created or changed from it: `.field(Order::customer).creatable(true)`; a many-to-many's field picks several and has neither button"
)]
pub trait BelongsToCursor: PickerCursor {}

/// A section just started: its own options follow it.
#[diagnostic::on_unimplemented(
    message = "`.description(..)` follows a section, but here it follows `{Self}`",
    label = "needs `.section(..)` right before it",
    note = "a description is the line under a section's heading: `.section(\"Visibility\").description(\"Who sees it.\")`; a field takes `.helper(..)`"
)]
pub trait SectionCursor: Cursor {}

/// A state where columns may be set: the form's, before its first field, or a section's, right
/// after it starts.
#[diagnostic::on_unimplemented(
    message = "`.columns(..)` sets the form's columns before its first field, or a section's right after `.section(..)`, but here it follows `{Self}`",
    label = "a field or a setting comes before it",
    note = "move it before the first field, or right after the section's `.section(..)`; a field takes several columns with `.span(..)`, or the whole row with `.wide()`"
)]
pub trait TakesColumns: Cursor {}

/// A state a section may start after: not a section still waiting for its first field.
#[diagnostic::on_unimplemented(
    message = "a section starts with a field, but `.section(..)` follows `{Self}`",
    label = "a section with no field before it",
    note = "name the earlier section's fields before the next `.section(..)`, or leave the empty one out"
)]
pub trait NotSection: Cursor {}

cursor! {
    OnField<T>, T => AfterSetting;
    OnBelongsToField<N>, N => AfterSetting;
    OnManyToManyField<N>, N => AfterSetting;
}

// A section isn't finished until a field follows it, so it isn't `Complete`, and a setting or a
// block after it leaves the chain waiting for that field.
#[diagnostic::do_not_recommend]
impl Cursor for OnSection {
    type Settled = OnSection;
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
impl SectionCursor for OnSection {}

#[diagnostic::do_not_recommend]
impl TakesColumns for NoItem {}
#[diagnostic::do_not_recommend]
impl TakesColumns for OnSection {}

#[diagnostic::do_not_recommend]
impl NotSection for NoItem {}
#[diagnostic::do_not_recommend]
impl NotSection for AfterSetting {}
#[diagnostic::do_not_recommend]
impl<T> NotSection for OnField<T> {}
#[diagnostic::do_not_recommend]
impl<N> NotSection for OnBelongsToField<N> {}
#[diagnostic::do_not_recommend]
impl<N> NotSection for OnManyToManyField<N> {}

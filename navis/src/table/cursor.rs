//! The item a table's chain is on, as a type: an option exists only after the item it
//! describes, and an option about a kind of value takes only a column of that kind.
//!
//! ```ignore
//! table                                    // Table<Product, NoItem>
//!     .column(Product::price_cents)        // Table<Product, OnColumn<i64>>
//!     .money_minor(Currency::USD)          // a column of whole numbers only
//!     .filter(Product::status)             // Table<Product, OnFilter<Status>>
//!     .default_sort(Product::name, Direction::Ascending)   // Table<Product, AfterSetting>
//! ```
//!
//! The states every container shares, [`NoItem`] and [`AfterSetting`], and the traits
//! [`Cursor`] and [`Complete`] are the panel's own; the items and the traits here are the
//! table's. A cursor is a zero-sized marker kept in `PhantomData`: it costs nothing when the
//! table is built and is gone before a request is served. An application never names one: a
//! resource's `fn table` returns `Table<Product>` and `#[navis::resource]` adds
//! `impl Complete`, and a helper writes `fn prices<C: Cursor>(t: Table<Order, C>) -> Table<Order, impl Complete>`.

use std::marker::PhantomData;

use serde::de::DeserializeOwned;

use crate::cursor::TakesAllowed;
use crate::cursor::cursor;
pub use crate::cursor::{AfterSetting, Complete, Cursor, ImageCursor, NoItem, OnImage};
use crate::form::probe::{self, ValueShape};
use crate::value::Textual;

/// A column of the model holding values of `T`, or the column of the related model a
/// belongs-to's column [shows](super::Table::show).
pub struct OnColumn<T>(PhantomData<fn() -> T>);

/// A column worked out from the row, holding values of `T`: the database doesn't hold it, so
/// it can't be sorted by or searched.
pub struct OnComputed<T>(PhantomData<fn() -> T>);

/// A count, a sum or another value of a to-many column's related records, of type `T`.
pub struct OnAggregate<T>(PhantomData<fn() -> T>);

/// The column of a relation whose method returns a query, leading to records of `N`: a
/// belongs-to, a has-one, a has-many or a relation through others, which look alike in their
/// type.
pub struct OnRelated<N>(PhantomData<fn() -> N>);

/// The column of a many-to-many relation, leading to records of `N`.
pub struct OnManyToMany<N>(PhantomData<fn() -> N>);

/// The column of a morph-to relation, leading to a record of any model of the `#[morph]` enum `E`.
pub struct OnMorph<E>(PhantomData<fn() -> E>);

/// A filter by a column holding values of `T`.
pub struct OnFilter<T>(PhantomData<fn() -> T>);

/// A filter through a relation whose method returns a query, to records of `N`.
pub struct OnRelatedFilter<N>(PhantomData<fn() -> N>);

/// A filter through a many-to-many relation to records of `N`.
pub struct OnManyToManyFilter<N>(PhantomData<fn() -> N>);

/// A filter by which models of the `#[morph]` enum `E` a morph-to leads to.
pub struct OnMorphFilter<E>(PhantomData<fn() -> E>);

/// A filter through a relation that keeps the rows with at least the number of related
/// records the user types: [`at_least`](super::Table::at_least).
pub struct OnCountFilter;

/// What a relation's column holds, the related records of `N`, which it shows by their titles:
/// text, so `.limit(..)` and `.wrap(..)` take it, and no other option about a kind of value.
pub struct RelatedRecord<N>(PhantomData<fn() -> N>);

/// A state whose last item is a column: the column's options follow it.
#[diagnostic::on_unimplemented(
    message = "a column's option follows its column, but here it follows `{Self}`",
    label = "needs a column right before it",
    note = "name the column first, `.column(Model::field).label(..)`, and put the column's options before `.filter(..)` and the table's settings"
)]
pub trait ColumnCursor: ValueCursor<Item = ColumnItem> {}

/// A state whose last item is a filter of a column: a filter's own options, such as its
/// [`kind`](super::Table::kind), follow it.
#[diagnostic::on_unimplemented(
    message = "a filter's option follows its filter, but here it follows `{Self}`",
    label = "needs a filter of a column right before it",
    note = "name the filter first: `.filter(Product::stock).kind(..)`; a relation's filter asks what its own options say"
)]
pub trait FilterCursor: ValueCursor<Item = FilterItem> {}

/// A state whose last item holds values of a type, a column's or a filter's: what
/// [`kind`](super::Table::kind) follows.
#[diagnostic::on_unimplemented(
    message = "a column's or a filter's option follows it, but here it follows `{Self}`",
    label = "needs a column or a filter right before it",
    note = "name the column or the filter first: `.column(Product::stock).kind(..)`, `.filter(Product::stock).kind(..)`; put the table's settings after them"
)]
pub trait ValueCursor: Cursor {
    /// The type of the column's values, as the model declares it.
    type Value;
    /// Which item it is: [`ColumnItem`] or [`FilterItem`].
    type Item;
}

/// The item of a [`ColumnCursor`]: a kind of it is a [`ColumnKind`](crate::kind::ColumnKind).
pub struct ColumnItem;

/// The item of a [`FilterCursor`]: a kind of it is a [`FilterKind`](crate::kind::FilterKind).
pub struct FilterItem;

/// A column the database holds, so the table may be sorted by it.
#[diagnostic::on_unimplemented(
    message = "`.sortable()` follows a column the database holds, but here it follows `{Self}`",
    label = "needs a column of the model, a relation's or an aggregate right before it",
    note = "a computed column is worked out from each row, so the database can't sort by it; after `.filter(..)` or a table's setting, name the column first: `.column(Model::field).sortable()`"
)]
pub trait SortableCursor: ColumnCursor {}

/// A column the table's search may look in.
#[diagnostic::on_unimplemented(
    message = "`.searchable()` follows a column the database holds, but here it follows `{Self}`",
    label = "needs a column of the model or a relation's right before it",
    note = "the search looks in text, whole numbers and an enum's values of the model's columns, and in a relation's records; a computed column, a count or a sum isn't held where the search looks"
)]
pub trait SearchableCursor: ColumnCursor {
    /// The kind of the column's values, for the table to check at start, when the type tells
    /// it: an enum carries no mark of its own in its type.
    #[doc(hidden)]
    fn kind() -> Option<ValueShape> {
        None
    }
}

/// A column of the model itself, whose value the record's form writes, so it may be changed in
/// the table.
#[diagnostic::on_unimplemented(
    message = "`.editable()` follows a column of the model, but here it follows `{Self}`",
    label = "needs a column the record's form writes right before it",
    note = "a cell is saved through the record's form: a computed column, a relation's, a count or a sum isn't a field of it, and an encrypted value or a picture is changed in the form; write `.column(Product::stock).editable()`, before `.filter(..)` and the table's settings"
)]
pub trait OwnColumnCursor: ColumnCursor {}

/// A column of the model itself, which the database adds up, averages or counts under the table.
#[diagnostic::on_unimplemented(
    message = "a footer follows a column of the model, but here it follows `{Self}`",
    label = "needs a column the database holds right before it",
    note = "the database works a footer out over every record the list finds: a computed column, a relation's, a count or a sum isn't a column of the model's table, and an encrypted value or a picture has nothing to add up; write `.column(Order::total_cents).footer_sum()`, before `.filter(..)` and the table's settings"
)]
pub trait FooterCursor: ColumnCursor {
    /// What the column's values are.
    #[doc(hidden)]
    fn kind() -> ValueShape;
}

/// A relation's column: the options about related records follow it.
#[diagnostic::on_unimplemented(
    message = "a relation's option follows a relation's column, but here it follows `{Self}`",
    label = "needs a relation's column right before it",
    note = "`.count()`, `.exists()`, `.at_most(..)` and `.without_expanding()` follow a relation the resource lists in `relations(..)`: `.column(Customer::orders).count()`"
)]
pub trait RelationCursor: ColumnCursor {
    /// The related model.
    type Related;
}

/// A relation's column leading to records of `N`: an aggregate of a column of `N` follows it.
#[diagnostic::on_unimplemented(
    message = "an aggregate of a column follows a relation's column, but here it follows `{Self}`",
    label = "needs a relation's column right before it",
    note = "a sum, a largest, a smallest or an average takes a column of the records the relation leads to: `.column(Customer::orders).sum(Order::total_cents)`"
)]
pub trait RelationTo<N>: RelationCursor<Related = N> {}

/// A relation's column that shows one record of `N`, whose column `.show(..)` may name.
#[diagnostic::on_unimplemented(
    message = "`.show(..)` follows a belongs-to's column, but here it follows `{Self}`",
    label = "needs a belongs-to's column right before it",
    note = "`.show(..)` names what a belongs-to's column shows of its record, a column of the model it leads to: `.column(Order::customer).show(Customer::name)`; a many-to-many's column shows titles, `.count()` or another aggregate"
)]
pub trait ShowsRecord<N>: RelationTo<N> {}

/// A filter of one box the user types in: a pause before what is typed applies follows it.
#[diagnostic::on_unimplemented(
    message = "`.debounce(..)` follows a filter the user types in, but here it follows `{Self}`",
    label = "needs a filter of text, or one `.at_least()` counts, right before it",
    note = "a pause applies to a box the user types in: a filter of text, or the number `.at_least()` asks for; values to tick apply at once, and a range of numbers or dates when the user is done with both its ends"
)]
pub trait TypedFilterCursor: Cursor {}

/// A relation's filter: the options that choose what it asks of the related records follow it.
#[diagnostic::on_unimplemented(
    message = "`.presence()`, `.records()` and `.at_least()` follow a relation's filter, but here they follow `{Self}`",
    label = "needs a has-many's or a many-to-many's filter right before it",
    note = "they choose, once, what the filter of a relation the resource lists asks of its records: `.filter(Customer::orders).at_least()`; a column's filter asks what its type does"
)]
pub trait RelationFilterCursor: Cursor {}

cursor! {
    OnColumn<T>, T => AfterSetting;
    OnComputed<T>, T => AfterSetting;
    OnAggregate<T>, T => AfterSetting;
    OnRelated<N>, N => AfterSetting;
    OnManyToMany<N>, N => AfterSetting;
    OnMorph<E>, E => AfterSetting;
    OnFilter<T>, T => AfterSetting;
    OnRelatedFilter<N>, N => AfterSetting;
    OnManyToManyFilter<N>, N => AfterSetting;
    OnMorphFilter<E>, E => AfterSetting;
    OnCountFilter => AfterSetting;
}

#[diagnostic::do_not_recommend]
impl<T> ValueCursor for OnColumn<T> {
    type Value = T;
    type Item = ColumnItem;
}
#[diagnostic::do_not_recommend]
impl<T> ColumnCursor for OnColumn<T> {}
#[diagnostic::do_not_recommend]
impl<T> ValueCursor for OnComputed<T> {
    type Value = T;
    type Item = ColumnItem;
}
#[diagnostic::do_not_recommend]
impl<T> ColumnCursor for OnComputed<T> {}
#[diagnostic::do_not_recommend]
impl<T> ValueCursor for OnAggregate<T> {
    type Value = T;
    type Item = ColumnItem;
}
#[diagnostic::do_not_recommend]
impl<T> ColumnCursor for OnAggregate<T> {}
#[diagnostic::do_not_recommend]
impl<N> ValueCursor for OnRelated<N> {
    type Value = RelatedRecord<N>;
    type Item = ColumnItem;
}
#[diagnostic::do_not_recommend]
impl<N> ColumnCursor for OnRelated<N> {}
#[diagnostic::do_not_recommend]
impl<N> ValueCursor for OnManyToMany<N> {
    type Value = RelatedRecord<N>;
    type Item = ColumnItem;
}
#[diagnostic::do_not_recommend]
impl<N> ColumnCursor for OnManyToMany<N> {}
// Its records are of several models, so no option about one model's columns follows it, and the
// database has no one column to search or to sort by.
#[diagnostic::do_not_recommend]
impl<E> ValueCursor for OnMorph<E> {
    type Value = RelatedRecord<E>;
    type Item = ColumnItem;
}
#[diagnostic::do_not_recommend]
impl<E> ColumnCursor for OnMorph<E> {}

// A column shown as a picture is the column it was.
#[diagnostic::do_not_recommend]
impl<C: ColumnCursor> ValueCursor for OnImage<C> {
    type Value = C::Value;
    type Item = ColumnItem;
}
#[diagnostic::do_not_recommend]
impl<C: ColumnCursor> ColumnCursor for OnImage<C> {}
#[diagnostic::do_not_recommend]
impl<C: SortableCursor> SortableCursor for OnImage<C> {}
#[diagnostic::do_not_recommend]
impl<C: SearchableCursor> SearchableCursor for OnImage<C> {
    fn kind() -> Option<ValueShape> {
        C::kind()
    }
}

#[diagnostic::do_not_recommend]
impl<T> ValueCursor for OnFilter<T> {
    type Value = T;
    type Item = FilterItem;
}
#[diagnostic::do_not_recommend]
impl<T> FilterCursor for OnFilter<T> {}

#[diagnostic::do_not_recommend]
impl<T> SortableCursor for OnColumn<T> {}
#[diagnostic::do_not_recommend]
impl<T> SortableCursor for OnAggregate<T> {}
#[diagnostic::do_not_recommend]
impl<N> SortableCursor for OnRelated<N> {}
#[diagnostic::do_not_recommend]
impl<N> SortableCursor for OnManyToMany<N> {}

// An `Encrypted` reads from nothing a form sends, so a column of one isn't edited in the table,
// whose page never holds its value.
#[diagnostic::do_not_recommend]
impl<T: DeserializeOwned> OwnColumnCursor for OnColumn<T> {}

#[diagnostic::do_not_recommend]
impl<T: DeserializeOwned> FooterCursor for OnColumn<T> {
    fn kind() -> ValueShape {
        probe::kind_of::<T>().0
    }
}

#[diagnostic::do_not_recommend]
impl<T: DeserializeOwned> SearchableCursor for OnColumn<T> {
    fn kind() -> Option<ValueShape> {
        Some(probe::kind_of::<T>().0)
    }
}
#[diagnostic::do_not_recommend]
impl<N> SearchableCursor for OnRelated<N> {}
#[diagnostic::do_not_recommend]
impl<N> SearchableCursor for OnManyToMany<N> {}

#[diagnostic::do_not_recommend]
impl<N> RelationCursor for OnRelated<N> {
    type Related = N;
}
#[diagnostic::do_not_recommend]
impl<N> RelationCursor for OnManyToMany<N> {
    type Related = N;
}
#[diagnostic::do_not_recommend]
impl<N> RelationTo<N> for OnRelated<N> {}
#[diagnostic::do_not_recommend]
impl<N> RelationTo<N> for OnManyToMany<N> {}
#[diagnostic::do_not_recommend]
impl<N> ShowsRecord<N> for OnRelated<N> {}

#[diagnostic::do_not_recommend]
impl<N> Textual for RelatedRecord<N> {}

#[diagnostic::do_not_recommend]
impl<T: Textual> TypedFilterCursor for OnFilter<T> {}
#[diagnostic::do_not_recommend]
impl TypedFilterCursor for OnCountFilter {}

// A relation whose method returns a query may be a belongs-to, which has one record a row
// leads to and nothing to count: its type is the same as a has-many's, so the table checks
// that at start (`TableSpec::last_to_many_filter`).
#[diagnostic::do_not_recommend]
impl<N> RelationFilterCursor for OnRelatedFilter<N> {}
#[diagnostic::do_not_recommend]
impl<N> RelationFilterCursor for OnManyToManyFilter<N> {}

/// Who gets an item is said after any column and any filter.
macro_rules! takes_allowed {
    ($($state:ty $(, $param:ident)* => $filter:literal;)*) => {
        $(
            #[diagnostic::do_not_recommend]
            impl<$($param),*> TakesAllowed for $state {
                const FILTER: bool = $filter;
            }
        )*
    };
}

takes_allowed! {
    OnColumn<T>, T => false;
    OnComputed<T>, T => false;
    OnAggregate<T>, T => false;
    OnRelated<N>, N => false;
    OnManyToMany<N>, N => false;
    OnMorph<E>, E => false;
    OnFilter<T>, T => true;
    OnRelatedFilter<N>, N => true;
    OnManyToManyFilter<N>, N => true;
    OnMorphFilter<E>, E => true;
    OnCountFilter => true;
}

// A column shown as a picture is the column it was.
#[diagnostic::do_not_recommend]
impl<C: TakesAllowed> TakesAllowed for OnImage<C> {
    const FILTER: bool = C::FILTER;
}

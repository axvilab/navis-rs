//! A resource's table: which columns it shows and how.
//!
//! A table starts with a column for every column of the model. Naming columns with
//! [`Table::column`] replaces that with the named ones, in the order they are named; the methods
//! that follow a column change it:
//!
//! ```ignore
//! fn table(table: Table<Product>) -> Table<Product> {
//!     table
//!         .column(Product::name).searchable().sortable()
//!         .column(Product::price_cents).label("Price").money_minor(Currency::USD).sortable()
//!         .column(Product::status).badge().color_for(Status::Active, Color::Success)
//! }
//! ```
//!
//! A belongs-to the resource lists in `relations(..)` is a column too: it shows the related
//! record's title through the related resource, or the column [`Table::show`] names, linked to
//! that record:
//!
//! ```ignore
//! table.column(Order::customer).show(Customer::name).searchable().sortable()
//! ```
//!
//! A morph-to the resource lists shows what the record is and its title, "Post · Knots": the
//! resource of each of its models gives them.
//!
//! A has-many or many-to-many relation shows the related records' titles, or a count or another
//! aggregate of them, of the records the user sees:
//!
//! ```ignore
//! table
//!     .column(Post::tags).at_most(2)
//!     .column(Customer::orders).count().sortable()
//!     .column(Customer::orders).sum(Order::total_cents).money_minor(Currency::USD)
//! ```

pub(crate) mod cell;
pub(crate) mod columns;
pub(crate) mod export;
pub(crate) mod filter;
pub(crate) mod list;

use std::any::{Any, TypeId};
use std::borrow::Cow;
use std::collections::HashMap;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use laravel::db::{Builder, Condition, Expr, IntoExpr, Value};
use laravel::http::Request;
use laravel::model::{Column, Eager, IntoHas, JoinItem, ManyToMany, Model, Morph, Numeric, Ordered, Relation};

use crate::Currency;
use crate::allowed::Rules;
use crate::form::ByColumn;
use crate::icon::Icon;
use crate::kind::{ImageKind, MinorMoneyKind, MoneyKind, Shows};
pub use crate::look::{Align, ButtonContent, Color, Screen, Width};
use crate::relation::{Related, RelationKind, RelationSpec};

mod all_rows;
mod build;
mod column_options;
pub mod cursor;
pub(crate) mod data;
pub(crate) mod footers;
mod groups;
mod many;
mod order;
mod row;
mod spec;
mod table_options;
pub(crate) mod tabs;

pub use self::all_rows::AllRows;
pub use self::cursor::{
    AfterSetting, ColumnCursor, ColumnItem, Complete, Cursor, FilterCursor, FilterItem, FooterCursor, ImageCursor,
    NoItem, OnAggregate, OnColumn, OnComputed, OnCountFilter, OnFilter, OnImage, OnManyToMany, OnManyToManyFilter,
    OnMorph, OnMorphFilter, OnRelated, OnRelatedFilter, OwnColumnCursor, RelatedRecord, RelationCursor,
    RelationFilterCursor, RelationTo, SearchableCursor, ShowsRecord, SortableCursor, TypedFilterCursor, ValueCursor,
};
pub(crate) use self::data::{Answer, Narrow, Seen};
pub use self::data::{
    CanFilter, CanGroup, CanSearch, CanSort, CanTab, CanTotal, DataRegistration, KindFor, QueryFilters, Rows, TableAsk,
    TableData, TableFooter, TableOf, ValueFilters,
};
pub(crate) use self::footers::Footer;
pub use self::groups::GroupOf;
pub(crate) use self::groups::{GroupBy, GroupSpec};
pub(crate) use self::many::*;
pub(crate) use self::order::RowOrder;
pub use self::row::TableRow;
pub(crate) use self::spec::*;
pub(crate) use self::tabs::TabSpec;

/// Where a row's actions show: all of them in the row's "⋯" menu, view and edit first, or as
/// buttons at the end of the row. [`Table::row_actions`],
/// [`Panel::row_actions`](crate::Panel::row_actions). A row that offers one thing only shows it
/// as a button, not as a menu. Delete is always the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RowActions {
    /// All in the menu, as without a placement.
    Menu,
    /// View, edit and every action as buttons.
    Inline,
    /// View, edit and this many actions as buttons, in the order the resource lists them, the rest in the menu.
    FirstInline(u8),
}

/// A size a user may pick for a table's pages: [`Table::page_sizes`],
/// [`Panel::page_sizes`](crate::Panel::page_sizes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PageSize {
    /// This many rows.
    Rows(u16),
    /// Every row, up to a thousand; past them the pages go on.
    All,
}

impl PageSize {
    /// The rows a page of this size holds.
    pub(crate) fn rows(self) -> u64 {
        match self {
            Self::Rows(rows) => u64::from(rows).clamp(1, list::ALL_ROWS),
            Self::All => list::ALL_ROWS,
        }
    }
}

/// Which way a column is sorted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Smallest first.
    Ascending,
    /// Largest first.
    Descending,
}

/// What [`Table::column`] takes: a column of the model, or a relation the resource lists in
/// `relations(..)`: a belongs-to shows the related record, a to-many relation the related
/// records' titles or an aggregate of them.
pub trait ColumnOf<M: TableRow, K> {
    /// The state of the table's chain once it is named.
    type Cursor: Cursor;

    /// The column of the table it names: the model's column `name`, or the relation `name`.
    #[doc(hidden)]
    fn named(self, relations: &[RelationSpec]) -> Result<Named<M>, String>;
}

/// A column [`ColumnOf`] names.
#[doc(hidden)]
pub struct Named<M>(NamedKind<M>);

impl<M> Named<M> {
    /// The column's name in the table.
    pub(crate) const fn name(&self) -> &'static str {
        match self.0 {
            NamedKind::Plain(name) | NamedKind::Many(name, _) => name,
        }
    }

    /// The column as a list of records picks it from the table.
    pub(crate) fn picked(self) -> crate::block::Picked {
        match self.0 {
            NamedKind::Plain(name) => crate::block::Picked::One(name),
            NamedKind::Many(name, _) => crate::block::Picked::Many(name),
        }
    }
}

enum NamedKind<M> {
    /// A column of the model, a belongs-to or a morph-to.
    Plain(&'static str),
    /// A to-many relation.
    Many(&'static str, Box<ManyColumn<M>>),
}

/// Tells [`ColumnOf`] a relation whose method returns a query of `N`: a belongs-to, a has-one,
/// a has-many or a relation through others.
pub struct ByQuery<N>(PhantomData<fn() -> N>);

/// Tells [`ColumnOf`] a many-to-many relation to `N` through `J`.
pub struct ByJoin<N, J>(PhantomData<fn() -> (N, J)>);

/// Tells [`ColumnOf`] a morph-to relation to the models of the `#[morph]` enum `E`.
pub struct ByMorph<E>(PhantomData<fn() -> E>);

impl<M: TableRow, T> ColumnOf<M, ByColumn<T>> for Column<M, T> {
    type Cursor = OnColumn<T>;

    fn named(self, _relations: &[RelationSpec]) -> Result<Named<M>, String> {
        Ok(Named(NamedKind::Plain(self.name())))
    }
}

/// The relation `F` of `relations`, or why a column, a filter or a field can't name it.
pub(crate) fn listed(relations: &[RelationSpec], method: TypeId) -> Result<&RelationSpec, String> {
    RelationSpec::find(relations, method)
        .ok_or_else(|| "names a relation its resource doesn't list; name it in the attribute: `relations(..)`".into())
}

impl<M: Model, N: Model, F: Fn(&M) -> Builder<N> + Copy + Send + Sync + 'static> ColumnOf<M, ByQuery<N>> for F {
    type Cursor = OnRelated<N>;

    fn named(self, relations: &[RelationSpec]) -> Result<Named<M>, String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        match relation.kind {
            RelationKind::BelongsTo { .. } => Ok(Named(NamedKind::Plain(relation.name))),
            RelationKind::Owned { .. } => Ok(Named(NamedKind::Many(
                relation.name,
                Box::new(ManyColumn::of(relation.name, self, N::META.name, true)),
            ))),
            _ => Err(format!("names `{}`, which a column can't show yet", relation.name)),
        }
    }
}

impl<M, N, J, F> ColumnOf<M, ByJoin<N, J>> for F
where
    M: Model,
    N: Model,
    J: JoinItem<N>,
    F: Fn(&M) -> ManyToMany<M, N, J> + Copy + Send + Sync + 'static,
{
    type Cursor = OnManyToMany<N>;

    fn named(self, relations: &[RelationSpec]) -> Result<Named<M>, String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        Ok(Named(NamedKind::Many(
            relation.name,
            Box::new(ManyColumn::of(relation.name, self, N::META.name, false)),
        )))
    }
}

impl<M, E, F> ColumnOf<M, ByMorph<E>> for F
where
    M: Model,
    E: Morph,
    F: IntoHas<M, Related = E> + 'static,
{
    type Cursor = OnMorph<E>;

    fn named(self, relations: &[RelationSpec]) -> Result<Named<M>, String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        Ok(Named(NamedKind::Plain(relation.name)))
    }
}

/// What [`Table::filter`] takes: a column of the model, or a relation the resource lists in
/// `relations(..)`: a belongs-to or many-to-many filters by the related records picked, a
/// has-many by whether there are any, a morph-to by which models its records are of.
pub trait FilterOf<M: TableRow, K> {
    /// The state of the table's chain once it is named.
    type Cursor: Cursor;

    /// The filter it names, or why it can't be one.
    #[doc(hidden)]
    fn filter(self, relations: &[RelationSpec]) -> Result<Filtered, String>;
}

/// A filter [`FilterOf`] names.
#[doc(hidden)]
pub struct Filtered(filter::FilterSpec);

impl Filtered {
    /// The filter's name in the list's address.
    pub(crate) const fn name(&self) -> &'static str {
        self.0.name
    }
}

impl<M: TableRow, T: serde::de::DeserializeOwned> FilterOf<M, ByColumn<T>> for Column<M, T> {
    type Cursor = OnFilter<T>;

    fn filter(self, _relations: &[RelationSpec]) -> Result<Filtered, String> {
        Ok(Filtered(filter::FilterSpec::of::<T>(self.name(), M::NAME)))
    }
}

impl<M: Model, N: Model, F: Fn(&M) -> Builder<N> + Copy + Send + Sync + 'static> FilterOf<M, ByQuery<N>> for F {
    type Cursor = OnRelatedFilter<N>;

    fn filter(self, relations: &[RelationSpec]) -> Result<Filtered, String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        let (by, kind) = match relation.kind {
            RelationKind::BelongsTo { foreign_key, owner } => (
                filter::FilterRelation::BelongsTo {
                    related: TypeId::of::<N>(),
                    foreign_key,
                    owner,
                },
                filter::FilterShape::Records,
            ),
            RelationKind::Owned { .. } => (
                filter::FilterRelation::Many {
                    related: TypeId::of::<N>(),
                    exists_where: Arc::new(move |condition| self.exists_where(condition)),
                    count_where: Arc::new(move |condition| self.count_where(condition)),
                },
                filter::FilterShape::Has,
            ),
            _ => {
                return Err(format!(
                    "filters by `{}`, which a filter can't go through yet",
                    relation.name
                ));
            }
        };
        Ok(Filtered(filter::FilterSpec::of_relation(
            relation.name,
            by,
            kind,
            M::META.name,
        )))
    }
}

impl<M, N, J, F> FilterOf<M, ByJoin<N, J>> for F
where
    M: Model,
    N: Model,
    J: JoinItem<N>,
    F: Fn(&M) -> ManyToMany<M, N, J> + Copy + Send + Sync + 'static,
{
    type Cursor = OnManyToManyFilter<N>;

    fn filter(self, relations: &[RelationSpec]) -> Result<Filtered, String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        let by = filter::FilterRelation::Many {
            related: TypeId::of::<N>(),
            exists_where: Arc::new(move |condition| self.exists_where(condition)),
            count_where: Arc::new(move |condition| self.count_where(condition)),
        };
        Ok(Filtered(filter::FilterSpec::of_relation(
            relation.name,
            by,
            filter::FilterShape::Records,
            M::META.name,
        )))
    }
}

impl<M, E, F> FilterOf<M, ByMorph<E>> for F
where
    M: Model,
    E: Morph,
    F: IntoHas<M, Related = E> + 'static,
{
    type Cursor = OnMorphFilter<E>;

    fn filter(self, relations: &[RelationSpec]) -> Result<Filtered, String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        let (RelationKind::MorphTo { type_column, id_column }, Related::Morph { parses }) =
            (&relation.kind, relation.related)
        else {
            return Err(format!("filters by `{}`, which isn't a morph-to", relation.name));
        };
        Ok(Filtered(filter::FilterSpec::of_relation(
            relation.name,
            filter::FilterRelation::Morph {
                type_column,
                id_column,
                parses,
            },
            filter::FilterShape::Kinds,
            M::META.name,
        )))
    }
}

/// Reads a value of type `T` the framework wrote into a row's JSON; empty when it is `null` or
/// can't be read.
fn from_json<T: serde::de::DeserializeOwned + Into<Value<'static>>>() -> FromJson {
    Arc::new(|json| match serde_json::from_value::<Option<T>>(json.clone()) {
        Ok(Some(value)) => value.into(),
        _ => Value::Text(None),
    })
}

/// When an input that searches as the user types sends what they typed. Enter sends it in every
/// case.
///
/// ```ignore
/// table.search_on(Trigger::Enter)
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Trigger {
    /// As the user types, once they pause for the debounce ([`Panel::debounce`](crate::Panel::debounce)).
    #[default]
    Typing,
    /// Only on Enter.
    Enter,
    /// When the input loses the focus with a changed value, and on Enter.
    Blur,
}

/// The `hx-trigger` events of typing in a box, sent once typing pauses for `debounce`.
pub(crate) fn typing(debounce: Duration) -> String {
    if debounce.is_zero() {
        return "input changed".to_owned();
    }
    format!("input changed delay:{}ms", debounce.as_millis())
}

/// The `hx-trigger` event of a box's committed value, on Enter or when it loses the focus. It
/// waits a tick: Enter also sends the box's form, at once, and htmx keeps one waiting send per
/// element, so the form's send takes its place and Enter sends one request, not two.
pub(crate) const COMMITTED: &str = "change delay:1ms";

impl Trigger {
    /// What, besides Enter, makes the table's search form send itself, as `hx-trigger` events
    /// of its search box; `None` when only Enter does. The form owns every trigger, so Enter's
    /// send takes the place of one still waiting for a pause in typing.
    pub(crate) fn search(self, debounce: Duration) -> Option<String> {
        match self {
            Self::Typing => Some(typing(debounce)),
            Self::Enter => None,
            Self::Blur => Some(COMMITTED.to_owned()),
        }
    }
}

/// The definition of a resource's table. See the [module](self) for how it is written.
///
/// `C` is the item the chain is on ([`cursor`]): the options that follow an item exist only
/// there, and an option about a kind of value takes only a column of that kind.
pub struct Table<M: TableOf, C = NoItem> {
    /// What the definition holds so far, whatever item the chain is on.
    spec: TableSpec<M::Row>,
    /// The item the chain is on: a marker, nothing at run time.
    cursor: PhantomData<fn() -> C>,
}

/// What a table's definition holds, as the panel keeps it. Every option's work is done here,
/// once per model; [`Table`] only adds the cursor, so its methods stay one line each.
#[derive(Clone)]
pub(crate) struct TableSpec<M: TableRow> {
    /// A column for every column of the model.
    generated: Vec<ColumnSpec<M>>,
    /// The columns the resource named; when there are none the generated ones are shown.
    named: Vec<ColumnSpec<M>>,
    /// How many rows a page shows to begin with, and which sizes the user may pick; the
    /// panel's when not set.
    pub(crate) per_page: Option<PageSize>,
    pub(crate) page_sizes: Option<Vec<PageSize>>,
    /// Pages at all: without them the table shows every row, up to a thousand.
    pub(crate) paginated: bool,
    /// Links to the first and the last page; the panel's choice when not set.
    pub(crate) extreme_links: Option<bool>,
    pub(crate) default_sort: Option<(&'static str, Direction)>,
    /// Whether the table counts its rows to show page numbers and a total.
    pub(crate) counted: bool,
    /// Whether the list opens as its user left it; the panel's choice when not set.
    pub(crate) remember: Option<bool>,
    /// Whether users save views of the list, in a panel that has them.
    pub(crate) saved_views: bool,
    /// What the table says when it has no rows at all: a heading and what to do about it.
    pub(crate) empty_state: Option<(String, String)>,
    /// The headings over groups of columns, as given.
    pub(crate) groups: Vec<String>,
    /// What users may group the rows by.
    pub(crate) row_groups: Vec<GroupSpec>,
    /// The column that keeps the order users give the rows.
    pub(crate) row_order: Option<RowOrder<M>>,
    /// Whether users may put the columns in their own order.
    pub(crate) reorderable: bool,
    /// How many columns the column manager's list takes.
    pub(crate) manager_columns: crate::form::Columns,
    /// Where a click on a row leads, instead of the row's form.
    pub(crate) row_url: Option<RowText<M>>,
    pub(crate) filters: Vec<filter::FilterSpec>,
    /// The tabs over the list, and whether "All" comes before them.
    pub(crate) tabs: Vec<TabSpec>,
    pub(crate) all_tab: bool,
    /// How long typing pauses before a search; the panel's when not set.
    pub(crate) search_debounce: Option<Duration>,
    /// How many of a filter's values its chip names; the panel's when not set.
    pub(crate) chip_values: Option<usize>,
    pub(crate) search_on: Trigger,
    /// Whether users may download the table as CSV.
    pub(crate) export: bool,
    /// How users may add records from a CSV file, when they may.
    pub(crate) import: Option<crate::import::ImportSpec>,
    /// Where the rows' actions show and how they look; the panel's when not set.
    pub(crate) row_actions: Option<RowActions>,
    pub(crate) action_content: Option<ButtonContent>,
    /// The relations the resource lists, which [`Table::column`] may name.
    relations: Vec<RelationSpec>,
}

impl<M: TableOf, C> Table<M, C> {
    /// The definition `spec`, its chain on the item `C`.
    #[inline]
    const fn at(spec: TableSpec<M::Row>) -> Self {
        Self {
            spec,
            cursor: PhantomData,
        }
    }

    /// The same table, its chain on no item.
    pub(crate) fn settled(self) -> Table<M> {
        Table::at(self.spec)
    }

    /// The finished table, as the panel keeps it.
    pub(crate) fn finished(mut self) -> TableSpec<M::Row> {
        self.spec.money_filters();
        self.spec
    }
}

impl<M: TableOf, C: Cursor> Table<M, C> {
    /// A setting of the whole table: `set` changes it, and the chain leaves the item it was on.
    #[inline]
    fn setting(mut self, set: impl FnOnce(&mut TableSpec<M::Row>)) -> Table<M, C::Settled> {
        set(&mut self.spec);
        Table::at(self.spec)
    }
}

/// A value given for a badge's colour or an icon, as the text its column's values are
/// compared by.
pub(crate) fn value_text(value: impl serde::Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(text)) => text,
        Ok(serde_json::Value::Number(number)) => number.to_string(),
        Ok(serde_json::Value::Bool(flag)) => flag.to_string(),
        other => panic!("Navis: a value of a column is given as a text or a number, not {other:?}"),
    }
}

/// Stops at start when the page sizes of a table or the panel (`whose`) are none, hold a size
/// of no rows or more than "All" shows, or leave out the size a page starts with.
#[track_caller]
pub(crate) fn pages_checked(owner: &str, whose: &str, sizes: &[PageSize], first: Option<PageSize>) {
    assert!(
        !sizes.is_empty(),
        "Navis: the {whose} of `{owner}` offers no page size; name at least one, or `.without_pages()`"
    );
    for size in sizes.iter().chain(first.as_ref()) {
        if let PageSize::Rows(rows) = size {
            assert!(
                (1..=list::ALL_ROWS).contains(&u64::from(*rows)),
                "Navis: the {whose} of `{owner}` offers pages of {rows} rows; a page holds 1 to {} rows, or `PageSize::All`",
                list::ALL_ROWS
            );
        }
    }
    if let Some(first) = first {
        assert!(
            sizes.iter().any(|size| size.rows() == first.rows()),
            "Navis: the {whose} of `{owner}` starts with pages of {} rows, which isn't one of its page sizes {sizes:?}",
            first.rows()
        );
    }
}

/// What the named widths mean for a column: narrow, medium, wide; a column is never full.
pub(crate) const COLUMN_WIDTHS: [&str; 4] = ["6rem", "12rem", "20rem", "100%"];

/// Whether `width` is a fixed width: named, or a length in px or rem.
fn fixed(width: Width) -> bool {
    match width {
        Width::Narrow | Width::Medium | Width::Wide => true,
        _ => width.length().is_some_and(|length| !length.is_percent()),
    }
}

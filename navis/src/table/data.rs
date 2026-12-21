//! Tables over rows the application reads itself, from wherever they are: [`TableData`].

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use laravel::db::{Condition, Value};
use laravel::http::Request;
use laravel::model::{Column, Model};
use serde::de::DeserializeOwned;

use super::cursor::{ColumnItem, Complete, FilterItem};
use super::list::{AnyData, Stored};
use super::{Direction, GroupBy, GroupSpec, Table, TableRow, cell};
use crate::kind::{FilterValue, RowFilterKind, ValueOf, value_as};

/// What a [`Table`] is of: a model, whose resource reads its records, or a [`TableData`], which
/// reads its rows itself. `#[navis::table_data]` writes it for a `TableData`.
#[doc(hidden)]
pub trait TableOf: 'static {
    /// What a row of the table is.
    type Row: TableRow;
    /// What a tab keeps: a condition of the model, or what the data says it is.
    type Narrow: Send + Sync + 'static;
    /// Which filter kinds the table takes: [`QueryFilters`] or [`ValueFilters`].
    type Filters;
}

/// Tells [`TableOf`] a table whose filters narrow a query: any [`FilterKind`](crate::kind::FilterKind).
#[doc(hidden)]
pub struct QueryFilters;

/// Tells [`TableOf`] a table whose filters are told as values: a [`RowFilterKind`].
#[doc(hidden)]
pub struct ValueFilters;

impl<M: Model> TableOf for M {
    type Row = M;
    type Narrow = Condition;
    type Filters = QueryFilters;
}

/// A kind `.kind(..)` gives a column or a filter of a table that takes it: on a [`TableData`]'s
/// table a filter's kind is a [`RowFilterKind`].
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` filters only through a query, which a table of `TableData` doesn't have",
    label = "not a `RowFilterKind<{T}>`",
    note = "a table of the application's own rows filters with a kind that says what it keeps as values: implement `navis::kind::RowFilterKind<T>` for it, or filter with a built-in kind"
)]
pub trait KindFor<Filters, Item, T> {
    /// What the kind keeps as values, when the table asks for them.
    fn value() -> Option<ValueOf>;
}

impl<K, Item, T> KindFor<QueryFilters, Item, T> for K {
    fn value() -> Option<ValueOf> {
        None
    }
}

impl<K, T> KindFor<ValueFilters, ColumnItem, T> for K {
    fn value() -> Option<ValueOf> {
        None
    }
}

impl<K: RowFilterKind<T>, T> KindFor<ValueFilters, FilterItem, T> for K {
    fn value() -> Option<ValueOf> {
        Some(value_as::<K, T>)
    }
}

/// Says that a [`TableData`] searches its rows as [`TableAsk::search`] asks, so its table's
/// columns may be [`searchable`](Table::searchable).
#[diagnostic::on_unimplemented(
    message = "`{Self}` doesn't search its rows",
    label = "a table searches only rows its data searches",
    note = "say that the data searches with `impl navis::CanSearch for {Self} {{}}`, and search the rows in `rows`: `ask.search()`"
)]
pub trait CanSearch {}

/// Says that a [`TableData`] sorts its rows as [`TableAsk::sort`] asks, so its table's columns
/// may be [`sortable`](Table::sortable) and it may have a [`default_sort`](Table::default_sort).
#[diagnostic::on_unimplemented(
    message = "`{Self}` doesn't sort its rows",
    label = "a table sorts only rows its data sorts",
    note = "say that the data sorts with `impl navis::CanSort for {Self} {{}}`, and sort the rows in `rows`: `ask.sort()`"
)]
pub trait CanSort {}

/// Says that a [`TableData`] filters its rows as [`TableAsk::filter`] asks, so its table may
/// have [filters](Table::filter).
#[diagnostic::on_unimplemented(
    message = "`{Self}` doesn't filter its rows",
    label = "a table filters only rows its data filters",
    note = "say that the data filters with `impl navis::CanFilter for {Self} {{}}`, and filter the rows in `rows`: `ask.filter(column)`"
)]
pub trait CanFilter {}

/// Says that a [`TableData`] keeps to the tab open, as [`TableAsk::tab`] asks, so its table may
/// have [tabs](Table::tab).
#[diagnostic::on_unimplemented(
    message = "`{Self}` doesn't narrow its rows to a tab",
    label = "a table has tabs only over rows its data narrows",
    note = "say that the data narrows with `impl navis::CanTab for {Self} {{}}`, and keep to the tab in `rows`: `ask.tab()`"
)]
pub trait CanTab {}

/// Says that a [`TableData`] works out what its columns come to, as [`TableAsk::footers`] asks,
/// so its table's columns may have [footers](Table::footer_sum).
#[diagnostic::on_unimplemented(
    message = "`{Self}` doesn't work out what its columns come to",
    label = "a table has footers only where its data works them out",
    note = "say that the data works them out with `impl navis::CanTotal for {Self} {{}}`, and give them in `rows`: `ask.footers()` and `Rows::with_footers(..)`"
)]
pub trait CanTotal {}

/// Says that a [`TableData`] puts its rows in groups, as [`TableAsk::group`] asks, so its table
/// may [group its rows](Table::group_rows_by).
#[diagnostic::on_unimplemented(
    message = "`{Self}` doesn't group its rows",
    label = "a table groups only rows its data groups",
    note = "say that the data groups with `impl navis::CanGroup for {Self} {{}}`, and give the rows of a group together in `rows`: `ask.group()`"
)]
pub trait CanGroup {}

/// A model's records are read by its resource, which does all of it.
macro_rules! by_resource {
    ($($marker:ident),*) => {
        $(
            #[diagnostic::do_not_recommend]
            impl<M: Model> $marker for M {}
        )*
    };
}

by_resource!(CanSearch, CanSort, CanFilter, CanTab, CanTotal, CanGroup);

/// Rows a table shows that aren't a resource's records: read from another database, a file, an
/// API or memory, by the application itself. Write it with `#[navis::table_data]`, which builds
/// and checks its table at start, as a resource's is:
///
/// ```ignore
/// #[derive(Clone, Debug, navis::TableRow)]
/// pub struct Trace {
///     #[table_row(key)]
///     pub id: String,
///     pub status: i32,
///     pub took_ms: f64,
/// }
///
/// pub struct Traces;
///
/// #[navis::table_data]
/// impl TableData for Traces {
///     type Row = Trace;
///     type Narrow = ();
///
///     fn table(table: Table<Traces>) -> Table<Traces> {
///         table.column(Trace::status).badge().column(Trace::took_ms).sortable()
///     }
///
///     async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
///         let (traces, total) = read_traces(ask.sort(), ask.offset(), ask.limit()).await?;
///         Ok(Rows::counted(traces, total))
///     }
/// }
///
/// impl CanSort for Traces {}
/// ```
///
/// The panel does what needs no rows: the columns and their looks, the column manager, the
/// filters' forms, the pages and their links, the address. The data does the rest, each part
/// only once it says it does: [`CanSearch`], [`CanSort`], [`CanFilter`], [`CanTab`],
/// [`CanTotal`] and [`CanGroup`]. A table asking for a part its data doesn't do doesn't
/// compile. A part asked for and never read, as a sort the data didn't look at, fails the page
/// in a debug build and is logged in a release one.
///
/// Rows that fit in memory need none of that: [`AllRows`](crate::AllRows) answers the ask as a
/// resource's list would, search, filters, sort, footers, groups and pages:
///
/// ```ignore
/// async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
///     Ok(AllRows::new(read_all_traces().await?).rows(&ask))
/// }
/// ```
pub trait TableData: Send + Sync + 'static {
    /// What a row is: a struct that derives [`TableRow`](derive@crate::TableRow).
    type Row: TableRow;

    /// What a [tab](Table::tab) keeps, as the data understands it: an enum of the
    /// application's, or `()` for a table without tabs.
    type Narrow: Send + Sync + 'static;

    /// The table as the screens show it: the same [`Table`] a resource has.
    fn table(table: Table<Self>) -> Table<Self, impl Complete>
    where
        Self: TableOf + Sized;

    /// The page of rows `ask` asks for: at most [`limit`](TableAsk::limit) of them after the
    /// first [`offset`](TableAsk::offset), found, sorted and narrowed as it asks. With how many
    /// there are in all, [`Rows::counted`], where the table [counts](TableAsk::counts) them; else
    /// whether more follow, [`Rows::more`].
    fn rows(&self, ask: TableAsk<'_, Self>) -> impl Future<Output = crate::Result<Rows<Self::Row>>> + Send
    where
        Self: Sized;

    /// How many rows `ask` finds, for the number on each [tab](Table::tab): asked once for every
    /// tab but the open one, whose number is the page's total. `None`, as it is unless written,
    /// leaves the tabs without numbers.
    fn count(&self, ask: TableAsk<'_, Self>) -> impl Future<Output = crate::Result<Option<u64>>> + Send
    where
        Self: Sized,
    {
        let _ = ask;
        async { Ok(None) }
    }
}

/// One thing a [`TableData`] works out of a column for its footer, over every row it finds:
/// [`TableAsk::footers`] asks for them, [`Rows::with_footers`] gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TableFooter {
    /// The sum of the values: [`footer_sum`](Table::footer_sum).
    Sum,
    /// Their average: [`footer_avg`](Table::footer_avg).
    Average,
    /// The smallest value, the start of [`footer_range`](Table::footer_range).
    Smallest,
    /// The largest value, its end.
    Largest,
    /// How many rows have a value: [`footer_count`](Table::footer_count).
    Count,
    /// How many rows say yes: the footer of a column of yes or no.
    Yes,
}

/// What a page of a table asks its [`TableData`] for. Each part the data reads only once it says
/// it does it: [`search`](Self::search) once it is [`CanSearch`], and so on.
pub struct TableAsk<'a, S: TableData> {
    pub(crate) request: &'a Request,
    pub(crate) search: Option<&'a str>,
    /// The columns the search looks in, each with the values of its enum whose words hold the
    /// search, when it shows an enum's.
    pub(crate) searched: Vec<(&'a str, Option<Vec<&'static str>>)>,
    pub(crate) sort: Option<(&'a str, Direction)>,
    pub(crate) filters: Vec<(&'a str, FilterValue<Value<'static>>)>,
    pub(crate) tab: Option<&'a S::Narrow>,
    pub(crate) footers: Vec<(&'a str, TableFooter)>,
    pub(crate) group: Option<&'a GroupSpec>,
    /// The panel's time zone, whose days a range of dates counts.
    pub(crate) zone: &'a laravel::time::tz::TimeZone,
    pub(crate) offset: u64,
    pub(crate) limit: u64,
    pub(crate) counts: bool,
    /// What the data has read of it.
    pub(crate) seen: &'a Seen,
}

/// What a [`TableData`] read of a [`TableAsk`].
#[derive(Default)]
pub(crate) struct Seen {
    pub search: AtomicBool,
    pub sort: AtomicBool,
    pub tab: AtomicBool,
    pub footers: AtomicBool,
    pub group: AtomicBool,
    /// The filters read, by their columns.
    pub filters: Mutex<Vec<String>>,
}

impl<S: TableData> TableAsk<'_, S> {
    /// The request of the page: its user, its time, what else it carries.
    pub const fn request(&self) -> &Request {
        self.request
    }

    /// How many rows to pass before the page's first.
    pub const fn offset(&self) -> u64 {
        self.offset
    }

    /// The most rows the page shows: [`rows`](TableData::rows) answers no more.
    pub const fn limit(&self) -> u64 {
        self.limit
    }

    /// Whether the table counts its rows, to show page numbers and a total: answer
    /// [`Rows::counted`] then, else [`Rows::more`].
    pub const fn counts(&self) -> bool {
        self.counts
    }

    /// The panel's time zone, on whose clock a range of days of a [filter](Self::filters)
    /// starts and ends.
    pub const fn zone(&self) -> &laravel::time::tz::TimeZone {
        self.zone
    }
}

impl<S: TableData + CanSearch> TableAsk<'_, S> {
    /// The text the rows are searched for in the [searchable](Table::searchable) columns, as
    /// the user typed it, without the spaces around it; `None` when there is no search. A row
    /// is found when one of those columns holds it, whatever its case.
    pub fn search(&self) -> Option<&str> {
        self.seen.search.store(true, Ordering::Relaxed);
        self.search
    }

    /// The columns [`search`](Self::search) looks in, for a reader that searches any column
    /// alike, as a query does. Each comes with the values of its enum whose words hold the
    /// search, when it shows an enum's: such a column finds the rows holding one of them, and
    /// none when there are none. Any other column finds text holding the search, whatever its
    /// case, and a whole number equal to it.
    pub fn searched(&self) -> impl Iterator<Item = (&str, Option<&[&'static str]>)> {
        self.seen.search.store(true, Ordering::Relaxed);
        self.searched.iter().map(|(column, words)| (*column, words.as_deref()))
    }
}

impl<S: TableData + CanSort> TableAsk<'_, S> {
    /// The column the rows are sorted by, one the table sorts by, and which way; `None` when
    /// neither the user nor the table's [`default_sort`](Table::default_sort) sorts them.
    /// Rows with no value come last whichever way.
    pub fn sort(&self) -> Option<(&str, Direction)> {
        self.seen.sort.store(true, Ordering::Relaxed);
        self.sort
    }
}

impl<S: TableData + CanFilter> TableAsk<'_, S> {
    /// What the table's filter of `column` keeps, in the column's own type; `None` when it isn't
    /// set or keeps every row.
    pub fn filter<T: DeserializeOwned>(&self, column: Column<S::Row, T>) -> Option<FilterValue<T>> {
        let name = column.name();
        if let Ok(mut read) = self.seen.filters.lock() {
            read.push(name.to_owned());
        }
        let (_, value) = self.filters.iter().find(|(filtered, _)| *filtered == name)?;
        let typed = typed(value);
        if typed.is_none() {
            tracing::warn!(
                "Navis: the filter of `{name}` of `{}` keeps {value:?}, which isn't a value of its column",
                <S::Row as TableRow>::NAME
            );
        }
        typed
    }

    /// Every filter set, by its column, with what it keeps as the database's values: for a
    /// reader that filters any column alike, as a query does. A range of days on a column of
    /// moments or of date-times keeps moments, from the first of its first day to the last of
    /// its last on the panel's clock, [`zone`](Self::zone); a date-time without a zone is held up
    /// to them as that clock shows them.
    pub fn filters(&self) -> &[(&str, FilterValue<Value<'static>>)] {
        if let Ok(mut read) = self.seen.filters.lock() {
            read.extend(self.filters.iter().map(|(column, _)| (*column).to_owned()));
        }
        &self.filters
    }
}

impl<S: TableData + CanTab> TableAsk<'_, S> {
    /// What the tab open keeps; `None` for "All".
    pub fn tab(&self) -> Option<&S::Narrow> {
        self.seen.tab.store(true, Ordering::Relaxed);
        self.tab
    }
}

impl<S: TableData + CanTotal> TableAsk<'_, S> {
    /// What to work out of which column, over every row found, for the footers: give each with
    /// [`Rows::with_footers`]. None when the table has no footers for its user.
    pub fn footers(&self) -> &[(&str, TableFooter)] {
        self.seen.footers.store(true, Ordering::Relaxed);
        &self.footers
    }
}

impl<S: TableData + CanGroup> TableAsk<'_, S> {
    /// The column whose rows go together, each group's rows one after another, in the order of
    /// [`sort`](Self::sort) within it; `None` when the rows aren't grouped.
    pub fn group(&self) -> Option<&str> {
        self.seen.group.store(true, Ordering::Relaxed);
        self.group.map(|group| group.field)
    }

    /// The column whose rows go together, as [`group`](Self::group), and which way the groups
    /// follow each other: as the [sort](Self::sort) goes when it is by the grouping column; else
    /// values from the smallest, and dates and moments from the latest. Rows with no value come
    /// last whichever way.
    pub fn group_order(&self) -> Option<(&str, Direction)> {
        self.seen.group.store(true, Ordering::Relaxed);
        let group = self.group?;
        let (sorted, direction) = self
            .sort
            .unwrap_or((<S::Row as TableRow>::key_name(), Direction::Descending));
        let direction = match group.by {
            _ if sorted == group.name => direction,
            GroupBy::Value => Direction::Ascending,
            GroupBy::Date | GroupBy::Day => Direction::Descending,
        };
        Some((group.field, direction))
    }
}

/// `value`, a filter's value, in the type of its column: `None` when it isn't one.
fn typed<T: DeserializeOwned>(value: &FilterValue<Value<'static>>) -> Option<FilterValue<T>> {
    let one = |value: &Value<'static>| -> Option<T> {
        let json = match cell::read(value.clone()).1? {
            cell::CellValue::Text(text) => serde_json::Value::String(text),
            cell::CellValue::Integer(number) => serde_json::Value::from(i64::try_from(number).ok()?),
            cell::CellValue::Number(number) => serde_json::Value::from(number),
            cell::CellValue::Boolean(flag) => serde_json::Value::Bool(flag),
            cell::CellValue::Json(json) => json,
            other => serde_json::Value::String(other.plain()),
        };
        serde_json::from_value(json).ok()
    };
    Some(match value {
        FilterValue::OneOf(values) => FilterValue::OneOf(values.iter().map(one).collect::<Option<_>>()?),
        FilterValue::Is(flag) => FilterValue::Is(*flag),
        FilterValue::Between { from, to } => FilterValue::Between {
            from: match from {
                Some(from) => Some(one(from)?),
                None => None,
            },
            to: match to {
                Some(to) => Some(one(to)?),
                None => None,
            },
        },
        FilterValue::Contains(text) => FilterValue::Contains(text.clone()),
    })
}

/// What a [`TableData`] answers for a page: its rows, and how many there are in all or whether
/// more follow, as the framework's paginators tell.
#[derive(Debug)]
pub struct Rows<R> {
    pub(crate) rows: Vec<R>,
    pub(crate) total: Answer,
    pub(crate) footers: Vec<(String, TableFooter, Value<'static>)>,
}

/// How many rows a [`TableData`] said there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Counted(u64),
    More(bool),
}

impl<R> Rows<R> {
    /// The page's rows, of `total` rows found in all: the table shows page numbers and a total.
    pub const fn counted(rows: Vec<R>, total: u64) -> Self {
        Self {
            rows,
            total: Answer::Counted(total),
            footers: Vec::new(),
        }
    }

    /// The page's rows, and whether more follow them: the table shows the next page and the one
    /// before, but no numbers.
    pub const fn more(rows: Vec<R>, has_more: bool) -> Self {
        Self {
            rows,
            total: Answer::More(has_more),
            footers: Vec::new(),
        }
    }

    /// What the columns come to over every row found, for the footers [`TableAsk::footers`] asks
    /// for: the column, the footer and its value. A value of no footer asked for is left out.
    ///
    /// ```ignore
    /// Rows::counted(traces, total).with_footers([("took_ms", TableFooter::Sum, Value::Double(Some(took)))])
    /// ```
    #[must_use]
    pub fn with_footers<'a>(
        mut self,
        footers: impl IntoIterator<Item = (&'a str, TableFooter, Value<'static>)>,
    ) -> Self {
        let footers = footers
            .into_iter()
            .map(|(column, footer, value)| (column.to_owned(), footer, value));
        self.footers.extend(footers);
        self
    }
}

/// A [`TableData`] as the panel keeps it, gathered by `#[navis::table_data]`: built and checked at
/// start.
#[doc(hidden)]
pub struct DataRegistration {
    pub(crate) name: fn() -> String,
    pub(crate) build: fn() -> Arc<dyn AnyData>,
}

impl DataRegistration {
    #[must_use]
    pub const fn of<S>() -> Self
    where
        S: TableData + TableOf<Row = <S as TableData>::Row, Narrow = <S as TableData>::Narrow, Filters = ValueFilters>,
        <S as TableData>::Row: std::fmt::Debug,
    {
        Self {
            name: name_of::<S>,
            build: || Arc::new(Stored::<S>::new(built::<S>(), name_of::<S>(), words_of::<S>())),
        }
    }
}

inventory::collect!(DataRegistration);

/// The name a [`TableData`] goes by in addresses and in what a user's browser keeps of its table:
/// its type's name in lower case with dashes, `recent-activity` for `RecentActivity`.
pub(crate) fn name_of<S>() -> String {
    crate::action::slug_of(&words_of::<S>())
}

/// What a [`TableData`] holds, as words: `Recent activity` for `RecentActivity`.
fn words_of<S>() -> String {
    crate::resource::words(crate::resource::short_name(std::any::type_name::<S>()))
}

/// The table of every [`TableData`] of the application, built and checked, by its name.
///
/// # Panics
///
/// When a table asks for what its data can't give, or a name is taken by another data or by one
/// of `resources`, whose addresses and the column manager's cookies are named alike.
pub(crate) fn all(resources: &[String]) -> BTreeMap<String, Arc<dyn AnyData>> {
    let mut all = BTreeMap::new();
    for registration in inventory::iter::<DataRegistration>() {
        let name = (registration.name)();
        assert!(
            !resources.contains(&name),
            "Navis: a `TableData` and a resource are both named `{name}`; give the resource another `SLUG`, or the data another name"
        );
        let before = all.insert(name.clone(), (registration.build)());
        assert!(
            before.is_none(),
            "Navis: two `TableData` are named `{name}`; give one of them another name"
        );
    }
    all
}

/// The table of `S`, built and checked.
///
/// # Panics
///
/// When the table asks for what its data can't give.
pub(crate) fn built<S>() -> super::TableSpec<<S as TableOf>::Row>
where
    S: TableData + TableOf,
{
    let table = S::table(Table::generated(Vec::new()))
        .finished()
        .checked()
        .mark_choices(&[]);
    table.data_checked(std::any::type_name::<S>());
    table
}

/// The tab of a [`TableData`], kept with the others whatever its type.
pub(crate) type Narrow = std::sync::Arc<dyn std::any::Any + Send + Sync>;

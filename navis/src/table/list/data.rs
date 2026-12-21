//! A [`TableData`]'s rows as a table reads them: what a page asks the data for, and the checks of
//! what it answers.

use std::sync::atomic::Ordering;

use std::any::Any;
use std::future::Future;

use laravel::db::Value;
use laravel::http::{Download, Request};
use laravel::stream::BoxStream;

use super::*;
use crate::kind::{FilterContext, FilterValue};
use crate::table::columns::Sent;
use crate::table::footers::Total;
use crate::table::{
    Answer, Borrowed, GroupSpec, Rows, Seen, TabSpec, TableAsk, TableData, TableFooter, TableOf, TableRow, export,
};

/// The rows of the data `data`, read for the page of `request`.
pub(crate) struct FromData<'a, S> {
    pub data: &'a S,
    pub request: &'a Request,
}

/// What a page asks of a table's data, worked out once from its address.
#[derive(Clone)]
pub(crate) struct Asked<'a> {
    pub search: Option<&'a str>,
    /// The columns searched, with the values of an enum's whose words hold the search.
    pub searched: Vec<(&'a str, Option<Vec<&'static str>>)>,
    pub sort: Option<(&'a str, Direction)>,
    pub filters: Vec<(&'a str, FilterValue<Value<'static>>)>,
    pub tab: Option<&'a TabSpec>,
    pub footers: Vec<(&'a str, TableFooter)>,
    pub group: Option<&'a GroupSpec>,
    /// The panel's time zone, whose days a range of dates counts.
    pub zone: TimeZone,
}

impl<'a> Asked<'a> {
    /// What the table of `shape` asks in `state`: what it searches, sorts, filters, keeps to,
    /// adds up and groups by, for its user.
    pub(crate) fn of<M: TableRow>(shape: &Shape<'a, M>, state: &'a ListState, cx: &FilterContext<'_>) -> Self {
        let filters = shape
            .chosen(state)
            .into_iter()
            .filter_map(|(filter, chosen)| match (&filter.shape, chosen) {
                (FilterShape::Kind(kind), Chosen::Kind(chosen)) => {
                    Some((filter.name, kind.value(chosen.as_ref(), cx)?))
                }
                _ => None,
            })
            .collect();
        let names = Names {
            i18n: cx.i18n,
            lang: cx.lang,
        };
        let search = Some(state.search.as_str()).filter(|search| !search.is_empty());
        let searched: Vec<(&str, Option<Vec<&'static str>>)> = shape
            .columns()
            .into_iter()
            .filter(|column| shape.is_searched(column))
            .map(|column| {
                let words = column
                    .choices
                    .as_deref()
                    .map(|choices| values_shown_with(choices, search.unwrap_or_default(), &names));
                (column.name.as_ref(), words)
            })
            .collect();
        let mut footers = Vec::new();
        for column in shape.columns() {
            for footer in &column.footers {
                let asked: &[TableFooter] = match footer {
                    Footer::Sum(_) => &[TableFooter::Sum],
                    Footer::Average => &[TableFooter::Average],
                    Footer::Range(_) => &[TableFooter::Smallest, TableFooter::Largest],
                    Footer::Count => &[TableFooter::Count],
                    Footer::Yes => &[TableFooter::Yes],
                };
                footers.extend(asked.iter().map(|asked| (column.name.as_ref(), *asked)));
            }
        }
        Self {
            search: search.filter(|_| !searched.is_empty()),
            searched,
            sort: shape.sort_asked(state),
            filters,
            tab: state.tab.as_deref().and_then(|slug| shape.table.tab(slug)),
            footers,
            group: shape.group(state),
            zone: cx.zone.clone(),
        }
    }

    /// The same, asking only which rows there are: for a count, or every row of a download.
    fn rows_only(&self, tab: Option<&'a TabSpec>, sorted: bool) -> Self {
        Self {
            sort: self.sort.filter(|_| sorted),
            tab,
            footers: Vec::new(),
            group: None,
            ..self.clone()
        }
    }

    /// The ask a [`TableData`] gets, which `seen` keeps what it reads of.
    fn ask<'b, S: TableData>(
        &'b self,
        request: &'b Request,
        seen: &'b Seen,
        (offset, limit, counts): (u64, u64, bool),
    ) -> TableAsk<'b, S> {
        TableAsk {
            request,
            search: self.search,
            searched: self.searched.clone(),
            sort: self.sort,
            filters: self.filters.clone(),
            tab: self.tab.and_then(TabSpec::narrow::<S::Narrow>),
            footers: self.footers.clone(),
            group: self.group,
            zone: &self.zone,
            offset,
            limit,
            counts,
            seen,
        }
    }

    /// Fails, or logs in a release build, when the data `name` was asked for something it
    /// didn't read: it would answer as though it wasn't asked.
    fn check(&self, seen: &Seen, name: &str) -> laravel::Result<()> {
        let read = |flag: &std::sync::atomic::AtomicBool| flag.load(Ordering::Relaxed);
        let mut missed = Vec::new();
        if let Some(search) = self.search.filter(|_| !read(&seen.search)) {
            missed.push(format!("to search for “{search}” (`ask.search()`)"));
        }
        if let Some((column, _)) = self.sort.filter(|_| !read(&seen.sort)) {
            missed.push(format!("to sort by `{column}` (`ask.sort()`)"));
        }
        let filtered = seen.filters.lock().map(|read| read.clone()).unwrap_or_default();
        for (column, _) in &self.filters {
            if !filtered.iter().any(|read| read == column) {
                missed.push(format!("to filter by `{column}` (`ask.filter(..)`)"));
            }
        }
        if let Some(tab) = self.tab.filter(|_| !read(&seen.tab)) {
            missed.push(format!("to keep to the tab “{}” (`ask.tab()`)", tab.label));
        }
        if !self.footers.is_empty() && !read(&seen.footers) {
            missed.push("for its footers (`ask.footers()`)".to_owned());
        }
        if let Some(group) = self.group.filter(|_| !read(&seen.group)) {
            missed.push(format!("to group by `{}` (`ask.group()`)", group.field));
        }
        if missed.is_empty() {
            return Ok(());
        }
        fault(format!("`{name}` was asked {} and didn't read it", missed.join(", ")))
    }
}

/// A [`TableData`] that answered what it wasn't asked: an error in a debug build, which fails the
/// page and the application's tests; in a release build the page goes on and the log says it.
fn fault(problem: String) -> laravel::Result<()> {
    if cfg!(debug_assertions) {
        return Err(laravel::Error::msg(format!("Navis: {problem}")));
    }
    tracing::warn!("Navis: {problem}");
    Ok(())
}

/// The name of `S` in messages: `Traces`.
fn name_of<S>() -> &'static str {
    crate::resource::short_name(std::any::type_name::<S>())
}

/// The page `number` of `per_page` rows that `asked` asks the data `data` for; counted, when
/// `counts`, and the last page when that is past the end.
pub(crate) async fn read<S>(
    data: &S,
    request: &Request,
    shape: &Shape<'_, <S as TableOf>::Row>,
    asked: &Asked<'_>,
    (mut number, per_page, counts): (u64, u64, bool),
    zone: &TimeZone,
) -> laravel::Result<Page<<S as TableOf>::Row>>
where
    S: TableData + TableOf<Row = <S as TableData>::Row>,
{
    let name = name_of::<S>();
    let answer: Rows<<S as TableOf>::Row> = loop {
        let offset = (number - 1).saturating_mul(per_page);
        let seen = Seen::default();
        let answer = data
            .rows(asked.ask::<S>(request, &seen, (offset, per_page, counts)))
            .await?;
        asked.check(&seen, name)?;
        // A page past the end shows the last one instead of an empty table.
        if let Answer::Counted(total) = answer.total
            && counts
        {
            let last = total.div_ceil(per_page).max(1);
            if number > last {
                number = last;
                continue;
            }
        }
        break answer;
    };
    let offset = (number - 1).saturating_mul(per_page);
    let Rows {
        mut rows,
        total: answered,
        footers,
    } = answer;
    if rows.len() as u64 > per_page {
        fault(format!(
            "`{name}` answered {} rows for a page of {per_page}; answer at most `ask.limit()`",
            rows.len()
        ))?;
        rows.truncate(usize::try_from(per_page).unwrap_or(usize::MAX));
    }
    let shown = rows.len() as u64;
    let (total, has_more) = match answered {
        Answer::Counted(total) => (counts.then_some(total), offset.saturating_add(shown) < total),
        Answer::More(more) => {
            if counts {
                fault(format!(
                    "`{name}` answered `Rows::more` for a table that counts its rows; answer `Rows::counted`, or leave the count out with `.without_count()`"
                ))?;
            }
            (None, more)
        }
    };
    let totals = totals(shape, asked, &footers, total.unwrap_or(shown));
    let groups = asked
        .group
        .map(|group| starts::<<S as TableOf>::Row>(group, &rows, zone))
        .unwrap_or_default();
    Ok(Page {
        rows,
        total,
        has_more,
        number,
        per_page,
        totals,
        groups,
    })
}

/// What the columns with footers come to, as the data gave them; `None` for a table without
/// footers.
fn totals<M: TableRow>(
    shape: &Shape<'_, M>,
    asked: &Asked<'_>,
    given: &[(String, TableFooter, Value<'static>)],
    records: u64,
) -> Option<Totals> {
    if asked.footers.is_empty() {
        return None;
    }
    let value = |column: &str, footer: TableFooter| {
        let found = given.iter().find(|(named, kind, _)| named == column && *kind == footer);
        found.and_then(|(_, _, value)| cell::read(value.clone()).1)
    };
    let mut columns = HashMap::new();
    for column in shape.columns() {
        if column.footers.is_empty() {
            continue;
        }
        let name = column.name.as_ref();
        let totals = column.footers.iter().map(|footer| {
            let (value, to) = match footer {
                Footer::Sum(_) => (value(name, TableFooter::Sum), None),
                Footer::Average => (value(name, TableFooter::Average), None),
                Footer::Range(_) => (value(name, TableFooter::Smallest), value(name, TableFooter::Largest)),
                Footer::Count => (value(name, TableFooter::Count), None),
                Footer::Yes => (value(name, TableFooter::Yes), None),
            };
            Total {
                footer: *footer,
                value,
                to,
            }
        });
        columns.insert(name.to_owned(), totals.collect());
    }
    Some(Totals { records, columns })
}

/// Where the groups of `rows`, a page of rows grouped by `group`, start: wherever the value
/// changes. The data tells nothing of a whole group, so its heading has no count or footers.
fn starts<M: TableRow>(group: &GroupSpec, rows: &[M], zone: &TimeZone) -> Vec<GroupStart> {
    let Some(field) = M::columns().iter().find(|field| field.name == group.field) else {
        return Vec::new();
    };
    let mut starts = Vec::new();
    let mut last = None;
    for (at, row) in rows.iter().enumerate() {
        let text = group.text(cell::read((field.value)(row)).1.as_ref(), zone);
        if at == 0 || last.as_ref() != Some(&text) {
            starts.push(GroupStart { at, totals: None });
            last = Some(text);
        }
    }
    starts
}

impl<S> FromData<'_, S>
where
    S: TableData + TableOf<Row = <S as TableData>::Row>,
{
    /// The links of the table's tabs: the open one holds `total` rows, each other one as many as
    /// the data counts.
    async fn tab_links(
        &self,
        shape: &Shape<'_, <S as TableOf>::Row>,
        asked: &Asked<'_>,
        total: Option<u64>,
        state: &ListState,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<Vec<TabLink>> {
        let entries = shape.tab_entries();
        let mut others = Vec::new();
        if total.is_some() {
            for entry in entries.iter().filter(|entry| !is_open(entry, state)) {
                let counted = asked.rows_only(*entry, false);
                let seen = Seen::default();
                let count = self
                    .data
                    .count(counted.ask::<S>(self.request, &seen, (0, 0, true)))
                    .await?;
                if count.is_some() {
                    counted.check(&seen, name_of::<S>())?;
                }
                others.push(count);
            }
        }
        Ok(shape.links(&entries, total, others, state, cx))
    }
}

impl<S> Reads for FromData<'_, S>
where
    S: TableData + TableOf<Row = <S as TableData>::Row>,
{
    type Row = <S as TableOf>::Row;

    async fn page(
        &self,
        shape: &Shape<'_, Self::Row>,
        state: &ListState,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<(Page<Self::Row>, Vec<TabLink>)> {
        let (number, per_page) = asked_page(shape, state, cx);
        // In a block of its own: the formatter isn't sent between threads.
        let asked = {
            let formats = Formats::new(cx.lang);
            Asked::of(shape, state, &cx.filter_context(&formats))
        };
        let counts = shape.table().counted;
        let page = read(
            self.data,
            self.request,
            shape,
            &asked,
            (number, per_page, counts),
            cx.zone,
        )
        .await?;
        let tabs = self.tab_links(shape, &asked, page.total, state, cx).await?;
        Ok((page, tabs))
    }

    async fn chunks(
        &self,
        shape: &Shape<'_, Self::Row>,
        state: &ListState,
        keys: Option<&[String]>,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<BoxStream<'static, laravel::Result<Vec<Self::Row>>>> {
        let asked = {
            let formats = Formats::new(cx.lang);
            Asked::of(shape, state, &cx.filter_context(&formats))
        };
        let asked = asked.rows_only(asked.tab, true);
        let mut chunks = Vec::new();
        let mut number = 1;
        loop {
            let page = read(
                self.data,
                self.request,
                shape,
                &asked,
                (number, export::CHUNK, false),
                cx.zone,
            )
            .await?;
            let mut rows = page.rows;
            let done = !page.has_more || rows.is_empty();
            if let Some(keys) = keys {
                rows.retain(|row| keys.contains(&row.key()));
            }
            if !rows.is_empty() {
                chunks.push(rows);
            }
            if done {
                break;
            }
            number += 1;
        }
        Ok(Box::pin(try_stream! {
            for chunk in chunks {
                yield chunk;
            }
        }))
    }
}

/// The future of what a stored table does with its data.
type Boxed<'a, T> = std::pin::Pin<Box<dyn Future<Output = laravel::Result<T>> + Send + 'a>>;

/// A [`TableData`]'s table as the panel keeps it, its data's type forgotten: built and checked at
/// start, and drawn for the data a page gives it.
pub(crate) trait AnyData: Send + Sync {
    /// Whether the table opens as its user left it, unless the panel says.
    fn remembers(&self, panel: Option<bool>) -> bool;

    /// What the empty table says it holds none of yet: its data's name as words, `Traces`, which
    /// the panel's languages may translate.
    fn plural(&self) -> &str;

    /// The table at `state` as the user of `request` gets it, with the rows `data` reads.
    fn list<'a>(
        &'a self,
        data: &'a (dyn Any + Send + Sync),
        request: &'a Request,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, TableView>;

    /// The address to open the table at `asked` with, the state `left` that the user left it at,
    /// as far as the table still has it for them; `None` when the address says something of the
    /// table, or nothing they had set is there any more.
    fn reopened(
        &self,
        request: &Request,
        asked: &ListState,
        left: &str,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<Option<String>>;

    /// The columns the user of `request` shows, as `sent` changes those `kept`.
    fn choose_columns(&self, request: &Request, kept: &Choices, sent: &Sent) -> laravel::Result<Choices>;

    /// Every row `data` finds at `state`, as CSV; `None` when the table doesn't offer it.
    fn export<'a>(
        &'a self,
        data: &'a (dyn Any + Send + Sync),
        request: &'a Request,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<Download>>;
}

/// The table of the data `S`, and the name it goes by.
pub(crate) struct Stored<S: TableOf> {
    table: TableSpec<<S as TableOf>::Row>,
    name: String,
    plural: String,
}

impl<S: TableOf> Stored<S> {
    pub(crate) const fn new(table: TableSpec<<S as TableOf>::Row>, name: String, plural: String) -> Self {
        Self { table, name, plural }
    }

    /// The data a page gave, as `S`.
    fn data_of(data: &(dyn Any + Send + Sync)) -> laravel::Result<&S> {
        data.downcast_ref::<S>()
            .ok_or_else(|| laravel::Error::msg("Navis: a `DataTable` was given data of another type"))
    }

    /// What the table leaves out for the user of `request`.
    fn withheld(&self, request: &Request) -> laravel::Result<Withheld> {
        self.table.withheld(request, &Borrowed::default())
    }
}

impl<S> AnyData for Stored<S>
where
    S: TableData + TableOf<Row = <S as TableData>::Row>,
    <S as TableOf>::Row: std::fmt::Debug,
{
    fn remembers(&self, panel: Option<bool>) -> bool {
        self.table.remembers(panel)
    }

    fn plural(&self) -> &str {
        &self.plural
    }

    fn list<'a>(
        &'a self,
        data: &'a (dyn Any + Send + Sync),
        request: &'a Request,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, TableView> {
        Box::pin(async move {
            let data = Self::data_of(data)?;
            let facts = Facts::of_rows::<<S as TableOf>::Row>();
            let shape = Shape::new(&self.table, Some(&facts), self.withheld(request)?);
            let state = shape.clean(state, cx);
            let (page, tabs) = FromData { data, request }.page(&shape, &state, cx).await?;
            // Rows of the application's own have no page, form or actions of the panel's.
            let rights: Vec<RowRights> = page
                .rows
                .iter()
                .map(|row| RowRights {
                    title: row.key(),
                    edit: false,
                    edit_refused: None,
                    view: false,
                    actions: Vec::new(),
                    selectable: false,
                    select_refused: None,
                })
                .collect();
            let related = PageRelated {
                titles: HashMap::new(),
                many: HashMap::new(),
                filters: HashMap::new(),
            };
            let mut view = view(&shape, &page, &rights, &[], &related, &state, cx);
            // A column's heading and footer sit where its cells do, as the first row's values
            // say: a model's table learns the same from its first record.
            if let Some(first) = view.rows.first() {
                for (column, cell) in view.columns.iter_mut().zip(&first.cells) {
                    column.align = cell.align;
                }
            }
            view.tabs = tabs;
            view.grouping = shape.grouping(&state, cx, |_| true);
            shape.head_groups(&mut view, &page, &HashMap::new(), &state, cx);
            Ok(view.with_pictures().await)
        })
    }

    fn reopened(
        &self,
        request: &Request,
        asked: &ListState,
        left: &str,
        cx: &ViewContext<'_>,
    ) -> laravel::Result<Option<String>> {
        let facts = Facts::of_rows::<<S as TableOf>::Row>();
        let shape = Shape::new(&self.table, Some(&facts), self.withheld(request)?);
        let left = ListState::from_query(left);
        let state = shape.fitting(&left, cx);
        // The plain table, when that is how the user left it; not what is left once nothing
        // they had set is there any more.
        let gone = state.is_plain() && !left.is_plain();
        Ok((!gone && !shape.says(asked)).then(|| state.url(cx.url)))
    }

    fn choose_columns(&self, request: &Request, kept: &Choices, sent: &Sent) -> laravel::Result<Choices> {
        let facts = Facts::of_rows::<<S as TableOf>::Row>();
        let shape = Shape::new(&self.table, Some(&facts), self.withheld(request)?);
        Ok(Arranged::new(&self.table, shape.columns(), kept).apply(sent))
    }

    fn export<'a>(
        &'a self,
        data: &'a (dyn Any + Send + Sync),
        request: &'a Request,
        state: &'a ListState,
        cx: &'a ViewContext<'a>,
    ) -> Boxed<'a, Option<Download>> {
        Box::pin(async move {
            if !self.table.export {
                return Ok(None);
            }
            let data = Self::data_of(data)?;
            let facts = Facts::of_rows::<<S as TableOf>::Row>();
            let shape = Shape::new(&self.table, Some(&facts), self.withheld(request)?);
            let state = shape.clean(state, cx);
            let (headings, columns) = export::columns(&shape, HashMap::new(), cx);
            let rows = FromData { data, request }.chunks(&shape, &state, None, cx).await?;
            let date = cx.zone.to_datetime(cx.now).date();
            let name = format!("{}-{date}.csv", self.name);
            // No column of the application's rows reads them as JSON.
            let json = |_: &<S as TableOf>::Row| serde_json::Value::Null;
            Ok(Some(export::download(
                name,
                &headings,
                (columns, json),
                Vec::new(),
                rows,
            )))
        })
    }
}

#[cfg(test)]
mod tests {
    use laravel::axum::body::Body;
    use laravel::model::Field;

    use super::*;
    use crate::i18n::I18n;
    use crate::language::Language;
    use crate::table::{CanFilter, CanSort, CanTab, CanTotal, Complete, Table, ValueFilters, data};

    #[derive(Clone, Debug)]
    struct Trace {
        id: String,
        status: i32,
        took: f64,
    }

    #[allow(non_upper_case_globals)]
    impl Trace {
        const status: laravel::model::Column<Self, i32> =
            laravel::model::Column::__new("Trace", "status", |row| &row.status, |row| &mut row.status);
        const took: laravel::model::Column<Self, f64> =
            laravel::model::Column::__new("Trace", "took", |row| &row.took, |row| &mut row.took);
    }

    impl TableRow for Trace {
        const NAME: &'static str = "Trace";

        fn columns() -> &'static [Field<Self>] {
            const COLUMNS: &[Field<Trace>] = &[
                Field {
                    name: "id",
                    field: "id",
                    value: |row| laravel::model::__value::<String>(&row.id),
                    required: false,
                    relations: &[],
                },
                Field {
                    name: "status",
                    field: "status",
                    value: |row| laravel::model::__value::<i32>(&row.status),
                    required: false,
                    relations: &[],
                },
                Field {
                    name: "took",
                    field: "took",
                    value: |row| laravel::model::__value::<f64>(&row.took),
                    required: false,
                    relations: &[],
                },
            ];
            COLUMNS
        }

        fn key_name() -> &'static str {
            "id"
        }
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Kept {
        Errors,
    }

    /// Traces in memory; `careless` leaves the sort unread, `overflowing` answers a row too
    /// many, `uncounted` answers whether more follow on a table that counts.
    #[derive(Default)]
    struct Traces {
        careless: bool,
        overflowing: bool,
        uncounted: bool,
    }

    impl TableOf for Traces {
        type Row = Trace;
        type Narrow = Kept;
        type Filters = ValueFilters;
    }

    impl TableData for Traces {
        type Row = Trace;
        type Narrow = Kept;

        fn table(table: Table<Self>) -> Table<Self, impl Complete> {
            table
                .column(Trace::status)
                .sortable()
                .column(Trace::took)
                .sortable()
                .footer_sum()
                .filter(Trace::status)
                .tab("Errors", Kept::Errors)
        }

        async fn rows(&self, ask: TableAsk<'_, Self>) -> crate::Result<Rows<Trace>> {
            let mut rows: Vec<Trace> = (1..=7)
                .map(|at| Trace {
                    id: at.to_string(),
                    status: if at % 3 == 0 { 500 } else { 200 + at },
                    took: f64::from(at) * 10.0,
                })
                .collect();
            if let Some(FilterValue::Between { from, to }) = ask.filter(Trace::status) {
                rows.retain(|row| from.is_none_or(|from| row.status >= from) && to.is_none_or(|to| row.status <= to));
            }
            if ask.tab() == Some(&Kept::Errors) {
                rows.retain(|row| row.status >= 500);
            }
            if !self.careless
                && let Some((column, direction)) = ask.sort()
            {
                rows.sort_by(|a, b| {
                    let order = match column {
                        "took" => a.took.total_cmp(&b.took),
                        _ => a.status.cmp(&b.status),
                    };
                    if direction == Direction::Descending {
                        order.reverse()
                    } else {
                        order
                    }
                });
            }
            let sum: f64 = rows.iter().map(|row| row.took).sum();
            let footers: Vec<_> = ask
                .footers()
                .iter()
                .map(|(column, footer)| (*column, *footer, Value::Double(Some(sum))))
                .collect();
            let total = rows.len() as u64;
            let keep = usize::try_from(ask.limit()).unwrap() + usize::from(self.overflowing);
            let page: Vec<Trace> = rows
                .into_iter()
                .skip(usize::try_from(ask.offset()).unwrap())
                .take(keep)
                .collect();
            let answer = if self.uncounted {
                Rows::more(page, false)
            } else {
                Rows::counted(page, total)
            };
            Ok(answer.with_footers(footers))
        }
    }

    impl CanSort for Traces {}
    impl CanFilter for Traces {}
    impl CanTab for Traces {}
    impl CanTotal for Traces {}

    /// The page `number` of two rows of `data` that the address `query` asks for.
    async fn page(data: &Traces, query: &str, number: u64) -> laravel::Result<Page<Trace>> {
        let table = data::built::<Traces>();
        let facts = Facts::of_rows::<Trace>();
        let shape = Shape::new(&table, Some(&facts), Withheld::default());
        let state = ListState::from_query(query);
        let i18n = I18n::new(&[Language::En], &[]).unwrap();
        let formats = Formats::new("en");
        let zone = TimeZone::UTC;
        let cx = FilterContext {
            lang: "en",
            i18n: &i18n,
            formats: &formats,
            zone: &zone,
            now: laravel::time::Timestamp::UNIX_EPOCH,
        };
        let asked = Asked::of(&shape, &state, &cx);
        let request = Request::from_http(laravel::axum::http::Request::new(Body::empty()));
        read(data, &request, &shape, &asked, (number, 2, true), &zone).await
    }

    fn ids(page: &Page<Trace>) -> Vec<&str> {
        page.rows.iter().map(|row| row.id.as_str()).collect()
    }

    #[tokio::test]
    async fn the_data_reads_its_filter_and_sort_in_their_own_types() {
        let page = page(&Traces::default(), "status=200..206&sort=-took", 1).await.unwrap();
        assert_eq!(ids(&page), ["5", "4"], "of 1, 2, 4, 5, the largest first");
        assert_eq!(page.total, Some(4));
        assert!(page.has_more);
        let totals = page.totals.unwrap();
        assert_eq!(totals.records, 4);
        assert_eq!(totals.columns["took"][0].value, Some(cell::CellValue::Number(120.0)));
    }

    #[tokio::test]
    async fn a_tab_gives_the_data_what_it_keeps() {
        let page = page(&Traces::default(), "tab=errors", 1).await.unwrap();
        assert_eq!(ids(&page), ["3", "6"]);
        assert_eq!(page.total, Some(2));
        assert!(!page.has_more);
    }

    #[tokio::test]
    async fn a_page_past_the_end_shows_the_last_one() {
        let page = page(&Traces::default(), "sort=took", 9).await.unwrap();
        assert_eq!(page.number, 4);
        assert_eq!(ids(&page), ["7"]);
    }

    #[tokio::test]
    async fn a_sort_the_data_never_read_fails_the_page() {
        let careless = Traces {
            careless: true,
            ..Traces::default()
        };
        let error = page(&careless, "sort=took", 1).await.map(|_| ()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("`Traces` was asked to sort by `took` (`ask.sort()`) and didn't read it"),
            "{error}"
        );
    }

    #[tokio::test]
    async fn more_rows_than_the_page_holds_fail_the_page() {
        let overflowing = Traces {
            overflowing: true,
            ..Traces::default()
        };
        let error = page(&overflowing, "", 1).await.map(|_| ()).unwrap_err();
        assert!(error.to_string().contains("answered 3 rows for a page of 2"), "{error}");
    }

    #[tokio::test]
    async fn a_counted_table_needs_a_count() {
        let uncounted = Traces {
            uncounted: true,
            ..Traces::default()
        };
        let error = page(&uncounted, "", 1).await.map(|_| ()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("answered `Rows::more` for a table that counts its rows"),
            "{error}"
        );
    }
}

//! The query behind a table's page: its shape, search, sort and filters, and the rows it loads.

use super::*;

/// A table with what is known about its columns: which are shown, searched and sorted.
pub(crate) struct Shape<'a, M: TableRow> {
    pub(super) table: &'a TableSpec<M>,
    facts: Option<&'a Facts>,
    /// What a related list leaves out as leading back to its record: the column its belongs-to
    /// back fills, or its to-many back; the list shows neither its columns nor its filter.
    pub(super) left_out: Option<&'a str>,
    /// What `.allowed(..)` keeps from the user: for them the table has none of it.
    pub(super) withheld: Withheld,
}

impl<'a, M: TableRow> Shape<'a, M> {
    pub(crate) fn new(table: &'a TableSpec<M>, facts: Option<&'a Facts>, withheld: Withheld) -> Self {
        Self {
            table,
            facts,
            left_out: None,
            withheld,
        }
    }

    /// The table without the column `column` (a belongs-to whose key it is included), or the
    /// columns of the to-many relation of that name, and its filter, as a related list shows it.
    pub(crate) const fn without(mut self, column: Option<&'a str>) -> Self {
        self.left_out = column;
        self
    }

    /// The filters the table offers.
    pub(crate) fn filters(&self) -> impl Iterator<Item = &'a FilterSpec> + '_ {
        self.table
            .filters
            .iter()
            .filter(|filter| self.left_out != Some(filter.held()) && !self.withheld.has_filter(filter))
    }

    /// Whether the user is kept from the table's column that shows or holds the model's column
    /// `name`.
    pub(crate) fn withholds(&self, name: &str) -> bool {
        let of_name = |column: &&ColumnSpec<M>| column.name == name || column.shows(name);
        self.table
            .columns()
            .iter()
            .filter(of_name)
            .any(|column| self.withheld.has_column(column))
    }

    /// The table's definition.
    pub(crate) const fn table(&self) -> &'a TableSpec<M> {
        self.table
    }

    pub(crate) fn kind(&self, column: &ColumnSpec<M>) -> Option<Kind> {
        self.facts
            .and_then(|facts| facts.kinds.get(column.name.as_ref()).copied())
    }

    /// The columns shown: the named ones, or of the generated ones those the model exposes and
    /// that don't hold a secret. Until a row has told what the model exposes, a generated table
    /// shows none: nothing is shown that might be hidden. Never one the user isn't allowed.
    pub(crate) fn columns(&self) -> Vec<&'a ColumnSpec<M>> {
        let mut columns = self.known_columns();
        columns.retain(|column| !self.withheld.has_column(column));
        columns
    }

    /// The columns the table shows whoever is allowed all of them.
    pub(crate) fn known_columns(&self) -> Vec<&'a ColumnSpec<M>> {
        let left_out = |column: &&ColumnSpec<M>| {
            self.left_out.is_some_and(|left_out| {
                left_out == column.field() || column.many.as_ref().is_some_and(|many| many.relation == left_out)
            })
        };
        if self.table.is_named() {
            return self.table.columns().iter().filter(|column| !left_out(column)).collect();
        }
        let Some(facts) = self.facts else {
            return Vec::new();
        };
        self.table
            .columns()
            .iter()
            .filter(|column| facts.exposed.contains(column.field()) && !is_secret(column.field()) && !left_out(column))
            .collect()
    }

    /// A named table searches the columns it marked; a generated one searches the columns a row
    /// showed to hold text.
    pub(crate) fn is_searched(&self, column: &ColumnSpec<M>) -> bool {
        match column.searchable {
            Some(searched) => searched,
            None => !self.table.is_named() && self.kind(column) == Some(Kind::Text),
        }
    }

    /// A named table sorts by the columns it marked; a generated one by the columns a row showed
    /// to have an order.
    pub(super) fn is_sorted(&self, column: &ColumnSpec<M>) -> bool {
        match column.sortable {
            Some(sorted) => sorted,
            None => !self.table.is_named() && self.kind(column).is_some_and(|kind| kind != Kind::Other),
        }
    }
}

impl<'a, M: Model> Shape<'a, M> {
    /// The conditions, one per searched column, of which a row must match one. An enum's column
    /// is searched by the words its values show in, in `names`' language or in English, and
    /// matches the values found.
    pub(crate) fn search(&self, term: &str, names: &Names<'_>) -> Vec<Condition> {
        let mut conditions = Vec::new();
        for column in self.columns() {
            // A relation's column is searched through its related records: `RelationQuery`.
            if !self.is_searched(column) || column.leads_to_one() || column.many.is_some() {
                continue;
            }
            let choices = column.choices.as_deref();
            conditions.extend(found::<M>(&column.name, choices, self.kind(column), term, names));
        }
        conditions
    }

    /// The first of the model's own columns that is searched.
    fn first_searched(&self) -> Option<&'a str> {
        self.columns()
            .into_iter()
            .find(|column| self.is_searched(column) && !column.leads_to_one() && column.many.is_none())
            .map(|column| column.name.as_ref())
    }

    /// The conditions that find `term` in the model's column `name`, by what a row showed it to
    /// hold: text holding the term, or a whole number equal to it; an enum's values by the words
    /// they show in, as [`search`](Self::search) finds them.
    pub(crate) fn search_column(&self, name: &str, term: &str, names: &Names<'_>) -> Vec<Condition> {
        if self.withholds(name) {
            return Vec::new();
        }
        let choices = self.table.spec(name).and_then(|column| column.choices.as_deref());
        let kind = self.facts.and_then(|facts| facts.kinds.get(name).copied());
        found::<M>(name, choices, kind, term, names).into_iter().collect()
    }
}

impl<'a, M: TableRow> Shape<'a, M> {
    /// The relation's column the table is sorted by in `state`, if it is.
    pub(crate) fn sorted_relation(&self, state: &ListState) -> Option<&'a ColumnSpec<M>> {
        let (name, _) = self.order(state);
        self.columns()
            .into_iter()
            .find(|column| column.name == name && (column.relation.is_some() || column.many.is_some()))
    }

    /// What the list opens with for its user, where its address says nothing: none of the filters
    /// they don't get.
    fn opening(&self, cx: &ViewContext<'_>) -> ListState {
        let mut opening = self.table.opens_with(cx.zone.to_datetime(cx.now).date());
        opening
            .filters
            .retain(|(name, _)| self.filters().any(|filter| filter.name == name.as_str()));
        opening
    }

    /// Whether the address `state` came from says anything of the table.
    pub(crate) fn says(&self, state: &ListState) -> bool {
        let named = |(name, _): &(String, String)| self.filters().any(|filter| filter.name == name.as_str());
        state.written_out || state.filters.iter().any(named)
    }

    /// Whether this is the resource's own list and opens as its user left it; a related list
    /// belongs to its record.
    fn remembers(&self, cx: &ViewContext<'_>) -> bool {
        cx.here == cx.url && self.table.remembers(cx.panel.remember_lists)
    }

    /// What is kept of `state` for the next time the list opens, as far as the table has it for
    /// its user: not the page, nor what they don't get.
    pub(crate) fn fitting(&self, state: &ListState, cx: &ViewContext<'_>) -> ListState {
        let columns = self.columns();
        let sorted = |name: &str| {
            columns
                .iter()
                .any(|column| column.name == name && self.is_sorted(column))
        };
        let (sizes, _) = page_sizes(self.table, cx.panel);
        ListState {
            search: match columns.iter().any(|column| self.is_searched(column)) {
                true => state.search.clone(),
                false => String::new(),
            },
            sort: state.sort.clone().filter(|(name, _)| sorted(name)),
            page: 1,
            per_page: state.per_page.filter(|size| sizes.contains(size)),
            tab: state.tab.clone().filter(|slug| self.table.tab(slug).is_some()),
            group: self.group(state).map(|group| group.name.to_owned()),
            filters: self.understood(state),
            view: self.view(state, cx),
            written_out: true,
        }
    }

    /// `state` as the next visit opens it, as an address writes it: `None` where the list opens so
    /// by itself.
    pub(super) fn left_at(&self, state: &ListState, cx: &ViewContext<'_>) -> Option<String> {
        if !self.remembers(cx) {
            return None;
        }
        let left = self.fitting(state, cx);
        (left != self.fitting(&self.opening(cx), cx)).then(|| left.query())
    }

    /// The view `state` was opened with, where the list has views.
    fn view(&self, state: &ListState, cx: &ViewContext<'_>) -> Option<i64> {
        state.view.filter(|_| self.table.saved_views && cx.panel.saved_views)
    }

    /// The filters `state` sets, by name, each written as the table understood it.
    fn understood(&self, state: &ListState) -> Vec<(String, String)> {
        self.chosen(state)
            .into_iter()
            .map(|(filter, chosen)| (filter.name.to_owned(), filter.write(&chosen)))
            .collect()
    }

    /// The table in `state`, which its address gave: what the list opens with when that says
    /// nothing of the table; else that state alone, with only the filters this table has, each
    /// written as the table understood it, and the tab it names, else the first. It is written out
    /// even when it is the plain table, where the plain address opens something else.
    pub(crate) fn clean(&self, state: &ListState, cx: &ViewContext<'_>) -> ListState {
        let opening = self.opening(cx);
        let written_out = !opening.is_plain() || self.remembers(cx) || cx.opens_with_view;
        if !self.says(state) {
            return ListState {
                page: 1,
                written_out,
                ..opening
            };
        }
        let named = state.tab.clone().filter(|slug| self.table.tab(slug).is_some());
        ListState {
            tab: named.or(opening.tab),
            group: self.group(state).map(|group| group.name.to_owned()),
            filters: self.understood(state),
            view: self.view(state, cx),
            written_out,
            ..state.clone()
        }
    }

    /// The filters `state` sets, in the table's order.
    pub(crate) fn chosen(&self, state: &ListState) -> Vec<(&'a FilterSpec, Chosen)> {
        self.filters()
            .filter_map(|filter| {
                let (_, text) = state.filters.iter().find(|(name, _)| name == filter.name)?;
                Some((filter, filter::read(filter, text)?))
            })
            .collect()
    }

    /// The table's column of the filter's name, which lends it a heading and its money.
    pub(super) fn column_of(&self, filter: &FilterSpec) -> Option<&'a ColumnSpec<M>> {
        self.table.columns().iter().find(|column| column.name == filter.name)
    }

    /// Whether the list in `state` is every record the user sees in the order of `column`, from the
    /// smallest: not searched, narrowed, on a tab or grouped.
    pub(crate) fn shows_all_by(&self, column: &str, state: &ListState) -> bool {
        self.order(state) == (column, Direction::Ascending)
            && state.search.is_empty()
            && state.filters.is_empty()
            && state.tab.is_none()
            && state.group.is_none()
    }

    /// The order asked for when the column may be sorted by, else the table's own, else newest
    /// first. The table's own never by a column the user isn't allowed: the order tells its values.
    pub(crate) fn order(&self, state: &ListState) -> (&'a str, Direction) {
        self.sort_asked(state).unwrap_or((M::key_name(), Direction::Descending))
    }

    /// The order asked for when the column may be sorted by, else the table's own; none when
    /// neither sorts the rows.
    pub(crate) fn sort_asked(&self, state: &ListState) -> Option<(&'a str, Direction)> {
        let asked = state.sort.as_ref().and_then(|(name, direction)| {
            let column = self.columns().into_iter().find(|column| column.name == name.as_str())?;
            self.is_sorted(column).then_some((column.name.as_ref(), *direction))
        });
        asked.or(self.table.default_sort.filter(|(name, _)| !self.withholds(name)))
    }
}

/// The condition that finds `term` in the model's column `name`, as the search looks in its
/// kind: an enum's `choices` by the words they show in, else what a row showed it to hold. The
/// column is named with its table, as [`key_column`] is.
fn found<M: Model>(
    name: &str,
    choices: Option<&[&'static str]>,
    kind: Option<Kind>,
    term: &str,
    names: &Names<'_>,
) -> Option<Condition> {
    let search = match choices {
        Some(_) => Search::Words,
        None => kind?.field_kind().search()?,
    };
    let column = || col(format!("{}.{name}", M::META.table));
    match search {
        Search::Contains => Some(column().contains(term)),
        Search::Equals => term.parse::<i64>().ok().map(|number| column().eq(number)),
        Search::Words => {
            let found = values_shown_with(choices?, term, names);
            (!found.is_empty()).then(|| column().is_in(found))
        }
    }
}

/// The values of an enum whose words hold `term`, in any case: as stored, in English, or in
/// `names`' language. So "norw" and "норв" both find `norway`, and the database is asked for
/// those values, not for words it doesn't hold.
pub(super) fn values_shown_with(values: &[&'static str], term: &str, names: &Names<'_>) -> Vec<&'static str> {
    let term = term.to_lowercase();
    values
        .iter()
        .copied()
        .filter(|value| {
            let english = crate::resource::words(value);
            let shown = names.value(|| english.clone());
            [*value, english.as_str(), shown.as_str()]
                .iter()
                .any(|text| text.to_lowercase().contains(&term))
        })
        .collect()
}

/// One page of a table's rows.
pub(crate) struct Page<M> {
    pub rows: Vec<M>,
    /// How many rows match, when the table counts them.
    pub total: Option<u64>,
    pub has_more: bool,
    /// The page shown: the one asked for, or the last one when that is past the end.
    pub number: u64,
    pub per_page: u64,
    /// What stands under the columns, when any has a footer.
    pub totals: Option<Totals>,
    /// Where the groups of rows start, when they are grouped.
    pub groups: Vec<GroupStart>,
}

/// The rows of `query`, the records the user sees, that `state` asks for, every page of them,
/// unordered: its search and filters.
pub(crate) fn query<M: Model>(
    mut query: Builder<M>,
    shape: &Shape<'_, M>,
    state: &ListState,
    related: &RelationQuery<M>,
    cx: &ViewContext<'_>,
) -> Builder<M> {
    if !state.search.is_empty() {
        let mut found = shape.search(&state.search, &cx.names());
        found.extend(related.search.iter().cloned());
        // `db::any` of nothing matches no row, which is right: nothing can be searched.
        query = query.filter(db::any(found));
    }
    // In a block of its own: the formatter isn't sent between threads, as the queries are.
    let conditions: Vec<_> = {
        let formats = Formats::new(cx.lang);
        let filters = cx.filter_context(&formats);
        shape
            .chosen(state)
            .into_iter()
            .filter_map(|(filter, chosen)| filter::condition(M::META.table, filter, &chosen, &filters))
            .collect()
    };
    for condition in conditions.into_iter().chain(related.filters.iter().cloned()) {
        query = query.filter(condition);
    }
    query
}

/// What a table's columns of relations add to its query: the conditions that find rows by
/// their related records, the related value the rows are sorted by, when they are, and what
/// loads the to-many columns' values with the rows, each with the condition that keeps the
/// related records the user sees.
pub(crate) struct RelationQuery<M> {
    pub search: Vec<Condition>,
    /// What the relations' filters set keep.
    pub filters: Vec<Condition>,
    pub sort: Option<Expr>,
    pub loads: Vec<(Load<M>, Condition)>,
}

impl<M> Default for RelationQuery<M> {
    fn default() -> Self {
        Self {
            search: Vec::new(),
            filters: Vec::new(),
            sort: None,
            loads: Vec::new(),
        }
    }
}

impl<M: Model> RelationQuery<M> {
    /// `query` loading the to-many columns' values with its rows.
    pub(crate) fn loaded(&self, mut query: Builder<M>) -> Builder<M> {
        for (load, condition) in &self.loads {
            query = load(query, condition.clone());
        }
        query
    }
}

/// `query` in the order `state` asks for: by the column, empty values last whichever way, and by
/// the key where values are equal, so every row has one place from page to page.
pub(crate) fn ordered<M: Model>(shape: &Shape<'_, M>, state: &ListState, query: Builder<M>) -> Builder<M> {
    in_order(query, shape.order(state), None)
}

/// `query` in `order`; `sort` is what a relation's column sorts by, in place of a column of the
/// model.
pub(super) fn in_order<M: Model>(
    query: Builder<M>,
    (name, direction): (&str, Direction),
    sort: Option<Expr>,
) -> Builder<M> {
    // By the table's name too: a relation's rows may come joined with another table that has
    // a column of the same name, such as `id`.
    let own = |column: &str| col(format!("{}.{column}", M::META.table));
    let key = M::META.key.name();
    if name == key && sort.is_none() {
        return query.order_by(by(own(key), direction));
    }
    let target = sort.unwrap_or_else(|| own(name));
    query
        .order_by(db::expr(target.clone().is_null()).asc())
        .order_by(by(target, direction))
        .order_by(own(key).asc())
}

pub(super) fn by(target: Expr, direction: Direction) -> db::Order {
    if direction == Direction::Descending {
        target.desc()
    } else {
        target.asc()
    }
}

/// The rows of `query` in `order`, `size` at a time, each chunk read after the last row of the
/// one before (by its value and key), not by an offset: every chunk costs the same however far
/// into the table it is, and a row isn't read twice or skipped when rows before it come or go.
/// Sorted by a relation's value (`sort`), which the rows don't hold, the chunks go by offset.
pub(crate) fn in_chunks<M: Model>(
    query: Builder<M>,
    order: (String, Direction),
    sort: Option<Expr>,
    size: u64,
) -> BoxStream<'static, laravel::Result<Vec<M>>> {
    if let Some(sort) = sort {
        return Box::pin(try_stream! {
            let mut offset = 0;
            loop {
                let rows = in_order(query.clone(), (&order.0, order.1), Some(sort.clone())).offset(offset).limit(size).get().await?;
                let full = rows.len() as u64 == size;
                if rows.is_empty() {
                    break;
                }
                yield rows;
                if !full {
                    break;
                }
                offset += size;
            }
        });
    }
    let (name, direction) = order;
    let key = M::META.key.name();
    let read = |row: &M, column: &str| -> Option<db::Value<'static>> {
        let field = M::META.columns.iter().find(|field| field.name == column)?;
        Some((field.value)(row).into_owned())
    };
    Box::pin(try_stream! {
        let mut after: Option<(Option<db::Value<'static>>, db::Value<'static>)> = None;
        loop {
            let mut page = query.clone();
            if let Some((value, last_key)) = after.clone() {
                page = page.filter(past(&name, direction, key, value, last_key));
            }
            let rows = in_order(page, (&name, direction), None).limit(size).get().await?;
            let full = rows.len() as u64 == size;
            let Some(last) = rows.last() else { break };
            let Some(last_key) = read(last, key) else { break };
            let value = if name == key { None } else { read(last, &name) };
            after = Some((value.filter(|value| cell::read(value.clone()).1.is_some()), last_key));
            yield rows;
            if !full {
                break;
            }
        }
    })
}

/// The rows after the one whose column `name` holds `value` (`None` when empty) and whose key is
/// `last_key`, in the order [`in_order`] reads them.
fn past(
    name: &str,
    direction: Direction,
    key: &'static str,
    value: Option<db::Value<'static>>,
    last_key: db::Value<'static>,
) -> Condition {
    let beyond = |column: &str, value: db::Value<'static>| {
        if direction == Direction::Descending {
            col(column).lt(value)
        } else {
            col(column).gt(value)
        }
    };
    if name == key {
        return beyond(key, last_key);
    }
    let later_key = col(key).gt(last_key);
    match value {
        // Among the empty values, which come last: only those with a later key.
        None => col(name).is_null() & later_key,
        Some(value) => col(name).is_null() | beyond(name, value.clone()) | (col(name).eq(value) & later_key),
    }
}

/// The model's key column, named with its table: a many-to-many's query joins another that may
/// have a column of that name.
pub(crate) fn key_column<M: Model>() -> Expr {
    col(format!("{}.{}", M::META.table, M::META.key.name()))
}

/// A record's key as text, as an address or a form names the record: `12`.
pub(crate) fn key_of<M: TableRow>(row: &M) -> String {
    TableRow::key(row)
}

/// The number of the page `state` asks for, one whose offset the database can hold, and how many
/// rows a page has.
pub(super) fn asked_page<M: TableRow>(shape: &Shape<'_, M>, state: &ListState, cx: &ViewContext<'_>) -> (u64, u64) {
    let (sizes, first) = page_sizes(shape.table, cx.panel);
    let per_page = state.per_page.filter(|size| sizes.contains(size)).unwrap_or(first);
    let last_possible = u64::try_from(i64::MAX).unwrap_or(u64::MAX) / per_page;
    (state.page.clamp(1, last_possible.max(1)), per_page)
}

/// Loads the page of rows that `state` asks for.
pub(crate) async fn load<M: Model>(
    base: Builder<M>,
    shape: &Shape<'_, M>,
    state: &ListState,
    related: RelationQuery<M>,
    cx: &ViewContext<'_>,
) -> laravel::Result<Page<M>> {
    let (mut number, per_page) = asked_page(shape, state, cx);
    let query = query(base, shape, state, &related, cx);
    let mut total = None;
    let totals = shape.totals(&query).await?;
    if shape.table.counted {
        let count = match &totals {
            Some(totals) => totals.records,
            None => query.clone().count().await?,
        };
        // A page past the end shows the last one instead of an empty table.
        number = number.min(count.div_ceil(per_page).max(1));
        total = Some(count);
    }

    let grouped = shape.group(state).map(|group| (group, query.clone()));
    let query = shape.by_group(query, state, related.sort.as_ref());
    let query = related.loaded(in_order(query, shape.order(state), related.sort.clone()));
    // One row more than the page holds tells whether another page follows.
    let offset = (number - 1).saturating_mul(per_page);
    let mut rows = query.offset(offset).limit(per_page.saturating_add(1)).get().await?;
    let has_more = rows.len() as u64 > per_page;
    rows.truncate(usize::try_from(per_page).unwrap_or(usize::MAX));
    let groups = match grouped {
        Some((group, found)) => shape.group_starts(group, &rows, &found, cx.zone).await?,
        None => Vec::new(),
    };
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

/// The records on either side of the one with `key` in the table `state` asks for: one query
/// of the page it shows, with a row more on each side. A record not on that page has none.
pub(crate) async fn neighbours<M: Model>(
    base: Builder<M>,
    shape: &Shape<'_, M>,
    state: &ListState,
    related: RelationQuery<M>,
    cx: &ViewContext<'_>,
    key: &str,
) -> laravel::Result<Neighbours> {
    let (number, per_page) = asked_page(shape, state, cx);
    let query = query(base, shape, state, &related, cx);
    let query = shape.by_group(query, state, related.sort.as_ref());
    let query = in_order(query, shape.order(state), related.sort.clone());
    let page_start = (number - 1).saturating_mul(per_page);
    let start = page_start.saturating_sub(1);
    let take = per_page.saturating_add(1).saturating_add(page_start - start);
    let keys: Vec<String> = query
        .offset(start)
        .limit(take)
        .get()
        .await?
        .iter()
        .map(key_of)
        .collect();
    let Some(at) = keys.iter().position(|found| found == key) else {
        return Ok(Neighbours::default());
    };
    let placed = |index: usize| {
        keys.get(index)
            .map(|key| (key.clone(), (start + index as u64) / per_page + 1))
    };
    Ok(Neighbours {
        previous: at.checked_sub(1).and_then(placed),
        next: placed(at + 1),
    })
}

/// The first row of `base` in the order `state` asks for, as a card shows it: one query, with
/// the to-many columns' values, and no count.
pub(crate) async fn first<M: Model>(
    base: Builder<M>,
    shape: &Shape<'_, M>,
    state: &ListState,
    related: RelationQuery<M>,
) -> laravel::Result<Page<M>> {
    let query = related.loaded(in_order(base, shape.order(state), related.sort.clone()));
    let rows = query.limit(1).get().await?;
    Ok(Page {
        rows,
        total: None,
        has_more: false,
        number: 1,
        per_page: 1,
        totals: None,
        groups: Vec::new(),
    })
}

/// The first rows of `base`, at most `limit`, that the search of `state` finds, without a count or
/// the to-many columns' values: those that hold it in the first searched column, which is what
/// names a record, then the others, each in the table's order. Two queries at most, and none when
/// no searched column can hold what is looked for.
pub(crate) async fn search_first<M: Model>(
    base: Builder<M>,
    shape: &Shape<'_, M>,
    state: &ListState,
    related: &RelationQuery<M>,
    cx: &ViewContext<'_>,
    limit: u64,
) -> laravel::Result<Vec<M>> {
    let anywhere = shape.search(&state.search, &cx.names());
    if related.search.is_empty() && anywhere.is_empty() {
        return Ok(Vec::new());
    }
    let first = |base: Builder<M>| {
        in_order(
            query(base, shape, state, related, cx),
            shape.order(state),
            related.sort.clone(),
        )
        .limit(limit)
    };
    let named = shape
        .first_searched()
        .map(|name| shape.search_column(name, &state.search, &cx.names()))
        .unwrap_or_default();
    // The first searched column is all there is to search: one query says it all.
    if named.is_empty() || (anywhere.len() == 1 && related.search.is_empty()) {
        return first(base).get().await;
    }
    let mut rows = first(base.clone().filter(db::any(named))).get().await?;
    if (rows.len() as u64) < limit {
        let keys: HashSet<String> = rows.iter().map(key_of).collect();
        let others = first(base).get().await?;
        rows.extend(others.into_iter().filter(|row| !keys.contains(&key_of(row))));
    }
    Ok(rows)
}

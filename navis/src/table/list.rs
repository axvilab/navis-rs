//! A table's page of rows: what the address bar asks for, the query, and what the template draws.
//!
//! The table's state lives in the address: `?search=rope&sort=-price&page=2&per_page=50`, where a
//! minus before the column sorts it largest first.

use std::collections::{HashMap, HashSet};

use laravel::db::{self, Builder, Condition, Expr, col};
use laravel::model::Model;
use serde::Serialize;

use super::cell::{self, Cell, CellContext, Kind};
use super::columns::{Arranged, Choices, GroupCell, Manager};
use super::filter::{self, Chosen, FilterKind, FilterSpec, Units};
use super::{
    ButtonContent, ColumnSpec, ColumnTitles, Direction, Load, Many, ManyCell, RowActions, Screen, Show, Table, Titled,
    Width,
};
use crate::format::Formats;
use crate::i18n::{I18n, Names};
use crate::icon::IconSet;
use laravel::stream::{BoxStream, try_stream};
use laravel::time::Timestamp;
use laravel::time::tz::TimeZone;

/// The most rows a page shows, for "All" or a table that isn't paginated: past it the pages
/// go on, so one page never reads a whole large table.
pub(crate) const ALL_ROWS: u64 = 1000;

/// A page size as the address writes it: `all` for "All".
fn size_text(size: u64) -> String {
    if size == ALL_ROWS {
        "all".to_owned()
    } else {
        size.to_string()
    }
}

/// The page sizes a user may pick from `table` in `panel`, and the one a page starts with:
/// the table's own, else the panel's. A table that isn't paginated offers none and shows them
/// all.
pub(crate) fn page_sizes<M: Model>(table: &Table<M>, panel: &crate::panel::Settings) -> (Vec<u64>, u64) {
    if !table.paginated {
        return (Vec::new(), ALL_ROWS);
    }
    let sizes = table.page_sizes.as_deref().unwrap_or(&panel.page_sizes);
    let mut sizes: Vec<u64> = sizes.iter().map(|size| size.rows()).collect();
    let first = table.per_page.unwrap_or(panel.per_page);
    if !sizes.contains(&first) {
        sizes.push(first);
    }
    sizes.sort_unstable();
    sizes.dedup();
    (sizes, first)
}

/// The longest search a table runs; the rest of a longer one is dropped.
const SEARCH_LIMIT: usize = 200;

/// A table's query string, as it arrives. Everything is text so a broken value is ignored instead
/// of failing the page.
#[laravel::query]
pub(crate) struct ListParams {
    search: Option<String>,
    sort: Option<String>,
    page: Option<String>,
    per_page: Option<String>,
}

/// What the address bar asks a table for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ListState {
    pub search: String,
    pub sort: Option<(String, Direction)>,
    pub page: u64,
    pub per_page: Option<u64>,
    /// The filters set, by name, as the address writes them: what it gave until the table has
    /// read them, then only what the table understood.
    pub filters: Vec<(String, String)>,
}

impl ListState {
    /// The state `params` and the rest of the query string ask for.
    pub(crate) fn parse(params: &ListParams, query: Option<&str>) -> Self {
        let search: String = params
            .search
            .as_deref()
            .unwrap_or("")
            .trim()
            .chars()
            .take(SEARCH_LIMIT)
            .collect();
        let sort = params
            .sort
            .as_deref()
            .filter(|sort| !sort.is_empty())
            .map(|sort| match sort.strip_prefix('-') {
                Some(name) => (name.to_owned(), Direction::Descending),
                None => (sort.to_owned(), Direction::Ascending),
            });
        let number = |text: &Option<String>| text.as_deref().and_then(|text| text.parse::<u64>().ok());
        Self {
            search,
            sort,
            page: number(&params.page).filter(|page| *page > 0).unwrap_or(1),
            per_page: match params.per_page.as_deref() {
                Some("all") => Some(ALL_ROWS),
                _ => number(&params.per_page).filter(|size| (1..=ALL_ROWS).contains(size)),
            },
            filters: filter::raw(query),
        }
    }

    /// The address of the table at `base` in this state. The first page and an empty search are
    /// left out, so the plain address is the plain table.
    pub(crate) fn url(&self, base: &str) -> String {
        let mut pairs: Vec<(&str, String)> = Vec::new();
        if !self.search.is_empty() {
            pairs.push(("search", self.search.clone()));
        }
        for (name, value) in &self.filters {
            pairs.push((name.as_str(), value.clone()));
        }
        if let Some((name, direction)) = &self.sort {
            let sign = if *direction == Direction::Descending { "-" } else { "" };
            pairs.push(("sort", format!("{sign}{name}")));
        }
        if let Some(size) = self.per_page {
            pairs.push(("per_page", size_text(size)));
        }
        if self.page > 1 {
            pairs.push(("page", self.page.to_string()));
        }
        if pairs.is_empty() {
            return base.to_owned();
        }
        let query: Vec<String> = pairs
            .iter()
            .map(|(name, value)| format!("{name}={}", encode(value)))
            .collect();
        format!("{base}?{}", query.join("&"))
    }

    pub(crate) fn with_page(&self, page: u64) -> Self {
        Self { page, ..self.clone() }
    }

    /// The state a table's address asks for, from its query string.
    pub(crate) fn from_query(query: &str) -> Self {
        let mut params = ListParams {
            search: None,
            sort: None,
            page: None,
            per_page: None,
        };
        for (name, value) in form_urlencoded::parse(query.as_bytes()) {
            let value = Some(value.into_owned());
            match name.as_ref() {
                "search" => params.search = value,
                "sort" => params.sort = value,
                "page" => params.page = value,
                "per_page" => params.per_page = value,
                _ => {}
            }
        }
        Self::parse(&params, Some(query))
    }
}

/// The records before and after one in a table's order, each by its key and the table's page
/// it is on.
#[derive(Debug, Default)]
pub(crate) struct Neighbours {
    pub previous: Option<(String, u64)>,
    pub next: Option<(String, u64)>,
}

/// `text` as a query string value.
pub(crate) fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            // Commas too, which join a filter's values: `status=active,draft`.
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b',' => out.push(char::from(byte)),
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// `text` as one segment of a path, such as a record's key in `/admin/products/{key}/edit`:
/// everything but letters, digits and `-_.~` percent-encoded, so a key holding `/`, `?`, `#`,
/// `%` or a space stays one segment and reads back as it was.
pub(crate) fn encode_segment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    // `.` and `..` alone would be read as the directory and its parent.
    match out.as_str() {
        "." => "%2E".to_owned(),
        ".." => "%2E%2E".to_owned(),
        _ => out,
    }
}

/// What a row told us about the model's columns: the framework's metadata doesn't say what a
/// column holds, but every value does, even an empty one.
pub(crate) struct Facts {
    kinds: HashMap<&'static str, Kind>,
    /// The columns the model shows in JSON. A generated table shows only these, so a password
    /// hash marked `#[serde(skip)]` never appears by itself.
    exposed: HashSet<&'static str>,
}

impl Facts {
    pub(crate) fn learn<M: Model + Serialize>(model: &M) -> Self {
        let json = serde_json::to_value(model).unwrap_or_default();
        let mut kinds = HashMap::new();
        let mut exposed = HashSet::new();
        for field in M::META.columns {
            kinds.insert(field.name, cell::read((field.value)(model)).0);
            if json.get(field.field).is_some() {
                exposed.insert(field.name);
            }
        }
        Self { kinds, exposed }
    }
}

/// Whether a column's name says it holds a secret, which a generated table never shows even
/// when the model shows it in JSON: a password or its hash, a token, a secret, a key to an API.
pub(crate) fn is_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["password", "secret", "token", "api_key", "apikey", "private_key"]
        .iter()
        .any(|word| name.contains(word))
}

/// A table with what is known about its columns: which are shown, searched and sorted.
pub(crate) struct Shape<'a, M: Model> {
    table: &'a Table<M>,
    facts: Option<&'a Facts>,
    /// What a related list leaves out as leading back to its record: the column its belongs-to
    /// back fills, or its to-many back; the list shows neither its columns nor its filter.
    left_out: Option<&'a str>,
}

impl<'a, M: Model> Shape<'a, M> {
    pub(crate) fn new(table: &'a Table<M>, facts: Option<&'a Facts>) -> Self {
        Self {
            table,
            facts,
            left_out: None,
        }
    }

    /// The table without the column `column` (a belongs-to whose key it is included), or the
    /// columns of the to-many relation of that name, and its filter, as a related list shows it.
    pub(crate) const fn without(mut self, column: Option<&'a str>) -> Self {
        self.left_out = column;
        self
    }

    /// The filters the table offers.
    pub(crate) fn filters(&self) -> impl Iterator<Item = &'a FilterSpec> + use<'a, M> {
        let left_out = self.left_out;
        self.table.filters.iter().filter(move |filter| {
            let held = match &filter.relation {
                Some(filter::FilterRelation::BelongsTo { foreign_key, .. }) => *foreign_key,
                _ => filter.name,
            };
            left_out != Some(held)
        })
    }

    /// The table's definition.
    pub(crate) const fn table(&self) -> &'a Table<M> {
        self.table
    }

    pub(crate) fn kind(&self, column: &ColumnSpec<M>) -> Option<Kind> {
        self.facts
            .and_then(|facts| facts.kinds.get(column.name.as_ref()).copied())
    }

    /// The columns shown: the named ones, or of the generated ones those the model exposes and
    /// that don't hold a secret. Until a row has told what the model exposes, a generated table
    /// shows none: nothing is shown that might be hidden.
    pub(crate) fn columns(&self) -> Vec<&'a ColumnSpec<M>> {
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
    fn is_sorted(&self, column: &ColumnSpec<M>) -> bool {
        match column.sortable {
            Some(sorted) => sorted,
            None => !self.table.is_named() && self.kind(column).is_some_and(|kind| kind != Kind::Other),
        }
    }

    /// The conditions, one per searched column, of which a row must match one. An enum's column
    /// is searched by the words its values show in, in `names`' language or in English, and
    /// matches the values found.
    pub(crate) fn search(&self, term: &str, names: &Names<'_>) -> Vec<Condition> {
        let mut conditions = Vec::new();
        for column in self.columns() {
            // A relation's column is searched through its related records: `RelationQuery`.
            if !self.is_searched(column) || column.relation.is_some() || column.many.is_some() {
                continue;
            }
            if let Some(values) = &column.choices {
                let found = values_shown_with(values, term, names);
                if !found.is_empty() {
                    conditions.push(col(&column.name).is_in(found));
                }
                continue;
            }
            match self.kind(column) {
                Some(Kind::Text) => conditions.push(col(&column.name).contains(term)),
                // A whole number is found by the number itself, such as an id.
                Some(Kind::Integer) => {
                    if let Ok(number) = term.parse::<i64>() {
                        conditions.push(col(&column.name).eq(number));
                    }
                }
                _ => {}
            }
        }
        conditions
    }

    /// The conditions that find `term` in the model's column `name`, by what a row showed it to
    /// hold: text holding the term, or a whole number equal to it; an enum's values by the words
    /// they show in, as [`search`](Self::search) finds them.
    pub(crate) fn search_column(&self, name: &str, term: &str, names: &Names<'_>) -> Vec<Condition> {
        if let Some(values) = self.table.spec(name).and_then(|column| column.choices.as_ref()) {
            let found = values_shown_with(values, term, names);
            return if found.is_empty() {
                Vec::new()
            } else {
                vec![col(name).is_in(found)]
            };
        }
        match self.facts.and_then(|facts| facts.kinds.get(name)) {
            Some(Kind::Text) => vec![col(name).contains(term)],
            Some(Kind::Integer) => term
                .parse::<i64>()
                .map(|number| col(name).eq(number))
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The relation's column the table is sorted by in `state`, if it is.
    pub(crate) fn sorted_relation(&self, state: &ListState) -> Option<&'a ColumnSpec<M>> {
        let (name, _) = self.order(state);
        self.columns()
            .into_iter()
            .find(|column| column.name == name && (column.relation.is_some() || column.many.is_some()))
    }

    /// `state` with only the filters this table has, each written as the table understood it.
    pub(crate) fn clean(&self, state: &ListState) -> ListState {
        let filters = self
            .chosen(state)
            .into_iter()
            .map(|(filter, chosen)| (filter.name.to_owned(), chosen.text()))
            .collect();
        ListState {
            filters,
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
    fn column_of(&self, filter: &FilterSpec) -> Option<&'a ColumnSpec<M>> {
        self.table.columns().iter().find(|column| column.name == filter.name)
    }

    fn units(&self, filter: &FilterSpec, formats: &Formats) -> Units {
        let minor_digits = self.column_of(filter).and_then(|column| match &column.show {
            Show::Money { currency, minor: true } => Some(formats.currency_digits(currency.code())),
            _ => None,
        });
        Units {
            whole: matches!(filter.kind, FilterKind::Number { whole: true }),
            minor_digits,
        }
    }

    /// The order asked for when the column may be sorted by, else the table's own, else newest
    /// first.
    pub(crate) fn order(&self, state: &ListState) -> (&'a str, Direction) {
        let asked = state.sort.as_ref().and_then(|(name, direction)| {
            let column = self.columns().into_iter().find(|column| column.name == name.as_str())?;
            self.is_sorted(column).then_some((column.name.as_ref(), *direction))
        });
        asked
            .or(self.table.default_sort)
            .unwrap_or((M::META.key.name(), Direction::Descending))
    }
}

/// The values of an enum whose words hold `term`, in any case: as stored, in English, or in
/// `names`' language. So "norw" and "норв" both find `norway`, and the database is asked for
/// those values, not for words it doesn't hold.
fn values_shown_with(values: &[&'static str], term: &str, names: &Names<'_>) -> Vec<&'static str> {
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
    let zone = cx.zone;
    if !state.search.is_empty() {
        let names = Names {
            i18n: cx.i18n,
            lang: cx.lang,
        };
        let mut found = shape.search(&state.search, &names);
        found.extend(related.search.iter().cloned());
        // `db::any` of nothing matches no row, which is right: nothing can be searched.
        query = query.filter(db::any(found));
    }
    // In a block of its own: the formatter isn't sent between threads, as the queries are.
    let conditions: Vec<_> = {
        let formats = Formats::new("en");
        shape
            .chosen(state)
            .into_iter()
            .filter_map(|(filter, chosen)| filter::condition(filter, &chosen, shape.units(filter, &formats), zone))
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
fn in_order<M: Model>(query: Builder<M>, (name, direction): (&str, Direction), sort: Option<Expr>) -> Builder<M> {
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

fn by(target: Expr, direction: Direction) -> db::Order {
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

/// A record's key as text, as an address or a form names the record: `12`.
pub(crate) fn key_of<M: Model>(model: &M) -> String {
    M::META
        .columns
        .iter()
        .find(|field| field.name == M::META.key.name())
        .and_then(|field| cell::read((field.value)(model)).1)
        .map(|key| key.plain())
        .unwrap_or_default()
}

/// Loads the page of rows that `state` asks for.
pub(crate) async fn load<M: Model>(
    base: Builder<M>,
    shape: &Shape<'_, M>,
    state: &ListState,
    related: RelationQuery<M>,
    cx: &ViewContext<'_>,
) -> laravel::Result<Page<M>> {
    let (sizes, first) = page_sizes(shape.table, cx.panel);
    let per_page = state.per_page.filter(|size| sizes.contains(size)).unwrap_or(first);
    let query = query(base, shape, state, &related, cx);

    // An offset the database can hold, whatever page the address asks for.
    let last_possible = u64::try_from(i64::MAX).unwrap_or(u64::MAX) / per_page;
    let mut number = state.page.clamp(1, last_possible.max(1));
    let mut total = None;
    if shape.table.counted {
        let count = query.clone().count().await?;
        // A page past the end shows the last one instead of an empty table.
        number = number.min(count.div_ceil(per_page).max(1));
        total = Some(count);
    }

    let query = related.loaded(in_order(query, shape.order(state), related.sort.clone()));
    // One row more than the page holds tells whether another page follows.
    let offset = (number - 1).saturating_mul(per_page);
    let mut rows = query.offset(offset).limit(per_page.saturating_add(1)).get().await?;
    let has_more = rows.len() as u64 > per_page;
    rows.truncate(usize::try_from(per_page).unwrap_or(usize::MAX));
    Ok(Page {
        rows,
        total,
        has_more,
        number,
        per_page,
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
    let (sizes, first) = page_sizes(shape.table, cx.panel);
    let per_page = state.per_page.filter(|size| sizes.contains(size)).unwrap_or(first);
    let query = query(base, shape, state, &related, cx);
    let query = in_order(query, shape.order(state), related.sort.clone());
    let last_possible = u64::try_from(i64::MAX).unwrap_or(u64::MAX) / per_page;
    let page_start = (state.page.clamp(1, last_possible.max(1)) - 1).saturating_mul(per_page);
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
    })
}

/// A column's heading.
#[derive(Debug, Serialize)]
pub(crate) struct Header {
    pub name: String,
    pub label: String,
    pub align: &'static str,
    /// The address that sorts by this column, or changes its direction, or stops sorting.
    pub sort_url: Option<String>,
    /// `asc` or `desc` when the table is sorted by this column.
    pub sorted: Option<&'static str>,
    /// The user hid the column; its cells are sent all the same, to show it again at once.
    pub hidden: bool,
    /// The narrowest window the column is shown in: `sm`, `md`, `lg`, `xl` or `2xl`.
    pub visible_from: Option<&'static str>,
    /// The heading's width, least and most width, as CSS.
    pub style: Option<String>,
    /// The cells' widest value, as CSS.
    pub cell_style: Option<String>,
    /// The column keeps to its values' width, leaving the room to spare to the text columns.
    pub shrink: bool,
    /// A long value goes on over more lines.
    pub wrap: bool,
}

/// Whether a column shows words, which take the room a table has to spare.
fn shows_text<M>(column: &ColumnSpec<M>, kind: Option<Kind>) -> bool {
    if let Some(many) = &column.many {
        return matches!(many.shows, Many::Titles(_));
    }
    if column.relation.is_some() {
        return column.show == Show::Auto;
    }
    column.show == Show::Auto && column.choices.is_none() && matches!(kind, None | Some(Kind::Text | Kind::Other))
}

/// The CSS of the headings and cells of `columns` for their widths: a share of the room to
/// spare becomes a share of the table when any column names one; a column of text takes one
/// by default, and the others keep to their values.
fn widths<M>(
    columns: &[&ColumnSpec<M>],
    kind: impl Fn(&ColumnSpec<M>) -> Option<Kind>,
) -> Vec<(Option<String>, Option<String>, bool)> {
    let text: Vec<bool> = columns.iter().map(|column| shows_text(column, kind(column))).collect();
    let share = |at: usize| match columns[at].width {
        Some(Width::Fr(share)) => u32::from(share),
        None if text[at] => 1,
        _ => 0,
    };
    let any_share = columns.iter().any(|column| matches!(column.width, Some(Width::Fr(_))));
    let shares: u32 = (0..columns.len()).map(share).sum();
    columns
        .iter()
        .enumerate()
        .map(|(at, column)| {
            let mut style = Vec::new();
            let width = match column.width {
                Some(width) => width.css(super::COLUMN_WIDTHS),
                None => None,
            };
            if let Some(width) = width {
                style.push(format!("--nv-col-width: {width}"));
            } else if any_share && share(at) > 0 {
                let percent = f64::from(share(at)) * 100.0 / f64::from(shares.max(1));
                style.push(format!("--nv-col-width: {percent:.2}%"));
            }
            if let Some(least) = column.min_width.and_then(|width| width.css(super::COLUMN_WIDTHS)) {
                style.push(format!("--nv-col-min: {least}"));
            }
            let cap = column
                .max_width
                .or(column.width.filter(|width| fixed_width(*width)))
                .and_then(|width| width.css(super::COLUMN_WIDTHS));
            if let Some(cap) = &cap {
                style.push(format!("--nv-col-max: {cap}"));
            }
            let shrink = column.width.is_none() && !text[at];
            let style = (!style.is_empty()).then(|| style.join("; "));
            (style, cap.map(|cap| format!("--nv-col-cap: {cap}")), shrink)
        })
        .collect()
}

#[derive(Debug, Serialize)]
pub(crate) struct Row {
    pub key: String,
    /// The address of the record's form.
    pub edit_url: String,
    /// The address of the record's own page, when the user may open it.
    pub view_url: Option<String>,
    /// What the record is called.
    pub title: String,
    pub cells: Vec<Cell>,
    /// Whether the user may change this record.
    pub editable: bool,
    /// The actions the user may run on this record, besides editing it: the resource's own and
    /// delete.
    pub actions: Vec<ActionButton>,
    /// Whether a bulk action may run on this record, so it has a box to select it.
    pub selectable: bool,
    /// Where a click on the row leads, when not to its form.
    pub url: Option<String>,
}

/// What the user may do with a row.
#[derive(Clone, Debug)]
pub(crate) struct RowRights {
    /// What the record is called.
    pub title: String,
    pub edit: bool,
    /// The record has its own page the user may open.
    pub view: bool,
    pub actions: Vec<ActionButton>,
    pub selectable: bool,
}

/// An action's button, in a row's actions or in the bar of the selected rows.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ActionButton {
    /// Where the action is sent.
    pub url: String,
    pub label: String,
    pub icon: Option<crate::Icon>,
    /// The palette colour of its button.
    pub color: &'static str,
    /// The question asked before it runs, when it asks one and has no form: the form asks it
    /// itself.
    pub confirm: Option<String>,
    /// What running it does, said under the question.
    pub explain: Option<String>,
    /// It asks for something first, in a form of its own.
    pub asks: bool,
    /// `inline` or `menu` when the action says where a row shows it.
    pub shown: Option<&'static str>,
    /// It is the built-in delete, the last of a row's actions.
    pub delete: bool,
}

/// A hidden field that keeps a part of the table's state when a form is sent.
#[derive(Debug, Serialize)]
pub(crate) struct Keep {
    pub name: String,
    pub value: String,
}

/// The fields a form of the table keeps for the state it doesn't change itself: the search, the
/// filters, the sort and the page size, all but `own`. A form starts again on the first page.
fn keeps(state: &ListState, own: &str) -> Vec<Keep> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    if !state.search.is_empty() {
        pairs.push(("search".into(), state.search.clone()));
    }
    pairs.extend(state.filters.iter().cloned());
    if let Some((name, direction)) = &state.sort {
        let sign = if *direction == Direction::Descending { "-" } else { "" };
        pairs.push(("sort".into(), format!("{sign}{name}")));
    }
    if let Some(size) = state.per_page {
        pairs.push(("per_page".into(), size_text(size)));
    }
    pairs
        .into_iter()
        .filter(|(name, _)| name != own)
        .map(|(name, value)| Keep { name, value })
        .collect()
}

/// A filter, as the toolbar draws it: a chip saying what it is set to, which opens its form.
#[derive(Debug, Serialize)]
pub(crate) struct FilterView {
    pub name: &'static str,
    pub label: String,
    /// `choice`, `boolean`, `range` or `text`; `select` for an enum of more values than fit
    /// as boxes to tick: a select of several, with a search box.
    pub kind: &'static str,
    /// The type of a range's boxes: `date` or `number`.
    pub input: &'static str,
    pub active: bool,
    /// What it is set to, in words: its first values, and how many more.
    pub summary: String,
    /// How many values the summary leaves out, as "+2".
    pub more: Option<String>,
    /// Every value it is set to, when the summary leaves some out.
    pub title: Option<String>,
    /// The values to tick: an enum's, or yes and no.
    pub options: Vec<FilterOption>,
    pub from: String,
    pub to: String,
    pub text: String,
    /// The rest of the table's state, which the filter's form sends along.
    pub keep: Vec<Keep>,
    /// The table without this filter.
    pub clear_url: String,
    /// When its form sends itself, as `hx-trigger`.
    pub trigger: String,
    /// What a range of money's boxes have before and after them: the currency's code.
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    /// A filter by records too many to list: where the select asks for those matching what is
    /// typed, and, without the script, the page to choose one on.
    pub pick: Option<FilterPick>,
    /// How many of the values picked its select of several shows as chips before it counts
    /// the rest, as the chip does.
    pub chip_values: usize,
    /// Where its form is fetched from when it opens, when the list came without the records it
    /// offers.
    pub load_url: Option<String>,
}

/// Where a filter by records finds the records to pick.
#[derive(Debug, Serialize)]
pub(crate) struct FilterPick {
    pub url: String,
    pub choose: String,
}

/// What a relation's filter offers on a page, read from the related resource: present only
/// when the user sees that resource.
#[derive(Debug, Default)]
pub(crate) struct RelationFilter {
    /// Every record a filter by records offers, when they are few; else `None`, and its select
    /// asks for them as the user types.
    pub all: Option<Vec<crate::resource::Offered>>,
    /// The records picked now, with their titles.
    pub picked: Vec<crate::resource::Offered>,
    pub pick: Option<FilterPick>,
    /// Whether the records it offers are left out, to be fetched when its form opens.
    pub later: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct FilterOption {
    pub value: String,
    pub label: String,
    pub checked: bool,
    /// The value's icon as SVG and its colour, from the table's column of the same name.
    pub icon: Option<String>,
    pub color: Option<&'static str>,
}

/// A chip's words for the values a filter is set to: the first `at_most`; how many more, as
/// "+2", apart, so it shows however long the first ones are; and every one of them when some are
/// left out.
fn chip_summary<T: AsRef<str>>(
    labels: &[T],
    at_most: usize,
    cx: &ViewContext<'_>,
) -> (String, Option<String>, Option<String>) {
    let all = labels.iter().map(AsRef::as_ref).collect::<Vec<_>>().join(", ");
    if labels.len() <= at_most {
        return (all, None, None);
    }
    let shown = labels[..at_most]
        .iter()
        .map(AsRef::as_ref)
        .collect::<Vec<_>>()
        .join(", ");
    let more = (labels.len() - at_most).to_string();
    let more = cx.i18n.get(cx.lang, "+:count", &[("count", more)]);
    (shown, Some(more), Some(all))
}

fn filter_view<M: Model>(
    shape: &Shape<'_, M>,
    filter: &FilterSpec,
    relation: Option<&RelationFilter>,
    state: &ListState,
    cx: &ViewContext<'_>,
    names: &crate::i18n::Names<'_>,
    formats: &Formats,
) -> FilterView {
    let chosen = shape
        .chosen(state)
        .into_iter()
        .find(|(spec, _)| spec.name == filter.name)
        .map(|(_, chosen)| chosen);
    let column = shape.column_of(filter);
    let words = |value: &str| cx.i18n.get(cx.lang, &crate::resource::words(value), &[]);
    let text = |key: &str| cx.i18n.get(cx.lang, key, &[]);
    let mut view = FilterView {
        name: filter.name,
        label: names.field(filter.name, column.and_then(|column| column.label.as_deref())),
        kind: "range",
        input: "number",
        active: chosen.is_some(),
        summary: String::new(),
        more: None,
        title: None,
        options: Vec::new(),
        from: String::new(),
        to: String::new(),
        text: String::new(),
        keep: keeps(state, filter.name),
        clear_url: ListState {
            filters: state
                .filters
                .iter()
                .filter(|(name, _)| name != filter.name)
                .cloned()
                .collect(),
            page: 1,
            ..state.clone()
        }
        .url(cx.here),
        trigger: String::new(),
        prefix: None,
        suffix: None,
        pick: None,
        chip_values: shape.table.chip_values.unwrap_or(cx.panel.chip_values),
        load_url: relation.filter(|relation| relation.later).map(|_| state.url(cx.here)),
    };
    match &filter.kind {
        FilterKind::Records => {
            let picked: &[String] = match &chosen {
                Some(Chosen::Records(keys)) => keys,
                _ => &[],
            };
            let found = relation.map(|relation| relation.picked.as_slice()).unwrap_or_default();
            let option = |record: &crate::resource::Offered| FilterOption {
                value: record.key.clone(),
                label: record.title.clone(),
                checked: picked.contains(&record.key),
                icon: None,
                color: None,
            };
            match relation.and_then(|relation| relation.all.as_ref()) {
                Some(all) => {
                    view.kind = if all.len() > crate::form::SEARCH_ABOVE {
                        "select"
                    } else {
                        "choice"
                    };
                    view.options = all.iter().map(option).collect();
                }
                // Too many to list: the select holds those picked and asks for the rest.
                None => {
                    view.kind = "select";
                    view.options = found.iter().map(option).collect();
                    view.pick = relation
                        .and_then(|relation| relation.pick.as_ref())
                        .map(|pick| FilterPick {
                            url: pick.url.clone(),
                            choose: pick.choose.clone(),
                        });
                }
            }
            // The titles in the order picked; a key the user doesn't see stays out of them.
            let labels: Vec<&str> = picked
                .iter()
                .filter_map(|key| found.iter().find(|record| &record.key == key))
                .map(|record| record.title.as_str())
                .collect();
            (view.summary, view.more, view.title) = chip_summary(&labels, view.chip_values, cx);
        }
        FilterKind::Has => {
            view.kind = "boolean";
            let flag = match chosen {
                Some(Chosen::Flag(flag)) => Some(flag),
                _ => None,
            };
            view.options = [
                ("", "Any", None),
                ("yes", "Some", Some(true)),
                ("no", "None", Some(false)),
            ]
            .into_iter()
            .map(|(value, label, means)| FilterOption {
                value: value.to_owned(),
                label: text(label),
                checked: flag == means,
                icon: None,
                color: None,
            })
            .collect();
            view.summary = flag
                .map(|flag| text(if flag { "Some" } else { "None" }))
                .unwrap_or_default();
        }
        FilterKind::Choice(values) => {
            view.kind = if values.len() > crate::form::SEARCH_ABOVE {
                "select"
            } else {
                "choice"
            };
            let ticked: &[&str] = match &chosen {
                Some(Chosen::Choices(ticked)) => ticked,
                _ => &[],
            };
            let marks = column.map(ColumnSpec::marks).unwrap_or_default();
            view.options = values
                .iter()
                .map(|value| FilterOption {
                    value: (*value).to_owned(),
                    label: words(value),
                    checked: ticked.contains(value),
                    icon: marks.icon(value),
                    color: marks.color(value),
                })
                .collect();
            let labels: Vec<String> = ticked.iter().map(|value| words(value)).collect();
            (view.summary, view.more, view.title) = chip_summary(&labels, view.chip_values, cx);
        }
        FilterKind::Boolean => {
            view.kind = "boolean";
            let flag = match chosen {
                Some(Chosen::Flag(flag)) => Some(flag),
                _ => None,
            };
            view.options = [("", "Any", None), ("yes", "Yes", Some(true)), ("no", "No", Some(false))]
                .into_iter()
                .map(|(value, label, means)| FilterOption {
                    value: value.to_owned(),
                    label: text(label),
                    checked: flag == means,
                    icon: None,
                    color: None,
                })
                .collect();
            view.summary = flag
                .map(|flag| text(if flag { "Yes" } else { "No" }))
                .unwrap_or_default();
        }
        FilterKind::AtLeast => {
            view.kind = "count";
            if let Some(Chosen::AtLeast(count)) = chosen {
                view.summary = cx.i18n.get(cx.lang, "At least :count", &[("count", count.to_string())]);
                view.text = count.to_string();
            }
        }
        FilterKind::Text => {
            view.kind = "text";
            if let Some(Chosen::Text(words)) = chosen {
                view.summary = format!("“{words}”");
                view.text = words;
            }
        }
        FilterKind::Date | FilterKind::Moment | FilterKind::Number { .. } => {
            let dates = !matches!(filter.kind, FilterKind::Number { .. });
            view.input = if dates { "date" } else { "number" };
            if let Some(Show::Money { currency, .. }) = column.map(|column| &column.show) {
                let (before, after) = formats.currency_affixes(currency.code());
                view.prefix = Some(before).filter(|text| !text.is_empty());
                view.suffix = Some(after).filter(|text| !text.is_empty());
            }
            if let Some(Chosen::Range { from, to }) = chosen {
                let money = column.and_then(|column| match &column.show {
                    Show::Money { currency, .. } => Some(currency.code()),
                    _ => None,
                });
                let shown = |end: &str| {
                    if dates {
                        end.parse().map_or_else(|_| end.to_owned(), |date| formats.date(date))
                    } else {
                        let number: f64 = end.replace(',', ".").parse().unwrap_or_default();
                        money.map_or_else(
                            || formats.number_between(number, 0, 2),
                            |currency| formats.money(number, currency),
                        )
                    }
                };
                view.summary = match (&from, &to) {
                    (Some(from), Some(to)) if from == to => shown(from),
                    (Some(from), Some(to)) => format!("{} – {}", shown(from), shown(to)),
                    (Some(from), None) => cx.i18n.get(cx.lang, "From :value", &[("value", shown(from))]),
                    (None, Some(to)) => cx.i18n.get(cx.lang, "Up to :value", &[("value", shown(to))]),
                    (None, None) => String::new(),
                };
                view.from = from.unwrap_or_default();
                view.to = to.unwrap_or_default();
            }
        }
    }
    // Values to tick apply at once; a single box to type in once typing pauses. A range's two
    // boxes apply together, when the user is done: Enter, its Apply button or, with the
    // script, leaving its form; so do the values picked in a select with search.
    view.trigger = if matches!(view.kind, "choice" | "boolean") {
        "change, submit".to_owned()
    } else if matches!(view.kind, "range" | "select") {
        "submit".to_owned()
    } else {
        format!(
            "{}, {}, submit",
            super::typing(filter.debounce.unwrap_or(cx.debounce)),
            super::COMMITTED
        )
    };
    view
}

#[derive(Debug, Serialize)]
pub(crate) struct Empty {
    pub heading: String,
    pub description: String,
    /// Nothing matched a search or the filters, as opposed to there being no rows at all.
    pub searching: bool,
    /// The buttons that clear what found nothing: the search, the filters, or each of them.
    pub clears: Vec<Clear>,
}

/// A button that clears the search or the filters.
#[derive(Debug, Serialize)]
pub(crate) struct Clear {
    pub label: String,
    pub url: String,
}

#[derive(Debug, Serialize)]
pub(crate) struct PageLink {
    pub number: u64,
    pub url: String,
    pub current: bool,
    /// A gap ("…") instead of a page.
    pub gap: bool,
}

#[derive(Debug, Serialize)]
pub(crate) struct Choice {
    pub value: String,
    pub label: String,
    /// The value's icon as SVG and its colour, borrowed from the table's column of the same
    /// name, for a select with search to draw.
    pub icon: Option<String>,
    pub color: Option<&'static str>,
    /// For a picker's record: its key, when the user may change it from the picker.
    pub edit: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct Pagination {
    /// How many records the list holds, when the table counts them.
    pub total: Option<u64>,
    pub overview: String,
    pub page_options: Vec<u64>,
    pub per_page_choices: Vec<Choice>,
    pub per_page_value: String,
    pub first_url: Option<String>,
    pub previous_url: Option<String>,
    pub next_url: Option<String>,
    pub last_url: Option<String>,
    pub pages: Vec<PageLink>,
    pub scroll_to_top: bool,
}

/// A table, as the list template draws it.
#[derive(Debug, Serialize)]
pub(crate) struct TableView {
    pub columns: Vec<Header>,
    /// The headings over groups of columns.
    pub groups: Option<Vec<GroupCell>>,
    pub manager: Option<Manager>,
    pub rows: Vec<Row>,
    pub searchable: bool,
    pub search: String,
    /// When the search box searches by itself, as `hx-trigger`; without it only Enter, which
    /// sends the search form, searches.
    pub search_trigger: Option<String>,
    /// The state the search form keeps: the sort and the page size.
    pub keep: Vec<Keep>,
    /// The state the page size form keeps: the search and the sort.
    pub per_page_keep: Vec<Keep>,
    /// The filters, set or not.
    pub filters: Vec<FilterView>,
    /// The table without its filters, when some are set.
    pub clear_filters_url: Option<String>,
    /// The table as it is shown now, to come back to after an action.
    pub here_url: String,
    /// Where the table as it is shown downloads as CSV, when it may.
    pub export_url: Option<String>,
    /// Whether any row shown may be selected for a bulk action, so the rows have boxes.
    pub selectable: bool,
    /// The bulk actions the user may run on some of the rows shown.
    pub bulk_actions: Vec<ActionButton>,
    /// Whether the user may change or run an action on any of the rows shown, so the rows have
    /// buttons.
    pub has_actions: bool,
    /// Whether the rows' actions besides editing go in a menu: when any row has more than one,
    /// or one without an icon, every row has the menu, so its place is the same on every row.
    pub row_menu: bool,
    /// Where the rows' actions show: `menu`, `inline` or `first` (the first `first_inline` of
    /// them); none for the panel's own rule.
    pub row_actions: Option<&'static str>,
    pub first_inline: u8,
    /// The rows' action buttons show their labels beside their icons.
    pub labelled: bool,
    /// The row's buttons show their labels without their icons.
    pub label_only: bool,
    pub empty: Option<Empty>,
    pub pagination: Option<Pagination>,
}

/// Where a table is and how to talk about it.
pub(crate) struct ViewContext<'a> {
    pub lang: &'a str,
    pub i18n: &'a I18n,
    pub icons: &'a IconSet,
    pub now: Timestamp,
    pub zone: &'a TimeZone,
    /// The table's own address, such as `/admin/products`: its records' forms and actions are
    /// under it.
    pub url: &'a str,
    /// Where the table's search, sorting, filters and pages lead: its own address, or that of
    /// a related list of its records.
    pub here: &'a str,
    /// The resource's plural label, for the empty state.
    pub plural: &'a str,
    /// What the user chose in the column manager.
    pub columns: &'a Choices,
    /// The panel's pause in typing before a box that works as the user types sends it.
    pub debounce: std::time::Duration,
    /// The panel, whose resources a relation's column reads the related records from.
    pub panel: &'a crate::panel::Settings,
    /// The addresses of the resources the user may see.
    pub visible: &'a [String],
}

impl ViewContext<'_> {
    /// What the application calls columns and values in the reader's language.
    pub(crate) const fn names(&self) -> Names<'_> {
        Names {
            i18n: self.i18n,
            lang: self.lang,
        }
    }
}

/// What the columns of relations show on a page: the related records of each, and the
/// to-many columns' values, by row, each by the column's name.
pub(crate) struct PageRelated<'a> {
    pub titles: HashMap<String, ColumnTitles<'a>>,
    pub many: HashMap<String, Vec<ManyCell>>,
    /// What the relations' filters offer, by the filter's name.
    pub filters: HashMap<&'static str, RelationFilter>,
}

/// The view of `page`; `rights` says for each of its rows what the user may do with it,
/// `bulk_actions` what they may do with the selected rows, and `related` what the columns of
/// relations show, by the column's name.
pub(crate) fn view<M: Model>(
    shape: &Shape<'_, M>,
    page: &Page<M>,
    rights: &[RowRights],
    bulk_actions: &[ActionButton],
    related: &PageRelated<'_>,
    state: &ListState,
    cx: &ViewContext<'_>,
) -> TableView {
    let text = |key: &str| cx.i18n.get(cx.lang, key, &[]);
    let formats = Formats::new(cx.lang);
    let cells = CellContext {
        lang: cx.lang,
        i18n: cx.i18n,
        formats: &formats,
        icons: cx.icons,
        now: cx.now,
        zone: cx.zone,
    };
    let names = crate::i18n::Names {
        i18n: cx.i18n,
        lang: cx.lang,
    };
    let arranged = Arranged::new(shape.table, shape.columns(), cx.columns);
    let columns = arranged.columns();
    // The state as shown: the page may have been pulled back to the last one.
    let state = &state.with_page(page.number);
    let (sorted_by, direction) = shape.order(state);
    let sorted_by_request = state.sort.as_ref().is_some_and(|(name, _)| name == sorted_by);

    let mut headers: Vec<Header> = columns
        .iter()
        .map(|column| {
            let sorted = (sorted_by_request && column.name == sorted_by).then_some(direction);
            // Sorting goes up, then down, then back to the table's own order.
            let next = match sorted {
                None => Some((column.name.to_string(), Direction::Ascending)),
                Some(Direction::Ascending) => Some((column.name.to_string(), Direction::Descending)),
                Some(Direction::Descending) => None,
            };
            Header {
                name: column.name.to_string(),
                label: names.field(&column.name, column.label.as_deref()),
                align: cell::align_of(column, shape.kind(column)).as_str(),
                visible_from: column.visible_from.and_then(Screen::as_str),
                sort_url: shape.is_sorted(column).then(|| {
                    ListState {
                        sort: next,
                        page: 1,
                        ..state.clone()
                    }
                    .url(cx.here)
                }),
                sorted: sorted.map(|direction| {
                    if direction == Direction::Ascending {
                        "asc"
                    } else {
                        "desc"
                    }
                }),
                hidden: arranged.hides(column),
                style: None,
                cell_style: None,
                shrink: false,
                wrap: column.wrap,
            }
        })
        .collect();
    for (header, (style, cell_style, shrink)) in headers.iter_mut().zip(widths(&columns, |column| shape.kind(column))) {
        header.style = style;
        header.cell_style = cell_style;
        header.shrink = shrink;
    }

    let rows: Vec<Row> = page
        .rows
        .iter()
        .zip(rights)
        .enumerate()
        .map(|(at, (model, rights))| Row {
            title: rights.title.clone(),
            edit_url: format!("{}/{}/edit", cx.url, encode_segment(&key_of(model))),
            view_url: rights.view.then(|| view_url(cx.url, &key_of(model))).flatten(),
            key: key_of(model),
            cells: columns
                .iter()
                .map(|column| {
                    match (
                        related.titles.get(column.name.as_ref()),
                        related.many.get(column.name.as_ref()),
                    ) {
                        (titles, Some(values)) => to_many(column, model, values.get(at), titles, &cells, cx),
                        (Some(titles), None) => titled(column, model, titles, &cells, cx),
                        (None, None) => cell::cell(column, model, &cells),
                    }
                })
                .collect(),
            editable: rights.edit,
            actions: rights.actions.clone(),
            selectable: rights.selectable,
            url: shape.table.row_url.as_ref().map(|address| address(model)),
        })
        .collect();

    // A computed column's kind shows only in its values, and so does the kind of what a
    // relation's column shows: its heading sits where they do.
    for (at, (header, column)) in headers.iter_mut().zip(&columns).enumerate() {
        if column.is_computed() || column.relation.is_some() || column.many.is_some() {
            let value = rows.iter().map(|row| &row.cells[at]).find(|cell| !cell.placeholder);
            if let Some(cell) = value {
                header.align = cell.align;
            }
        }
    }

    let searching = !state.search.is_empty();
    let filtered = !state.filters.is_empty();
    let clear_filters_url = ListState {
        filters: Vec::new(),
        page: 1,
        ..state.clone()
    }
    .url(cx.here);
    let clear_search_url = ListState {
        search: String::new(),
        page: 1,
        ..state.clone()
    }
    .url(cx.here);
    let empty = rows.is_empty().then(|| {
        let clear_search = || Clear {
            label: text("Clear search"),
            url: clear_search_url.clone(),
        };
        let clear_filters = || Clear {
            label: text("Clear filters"),
            url: clear_filters_url.clone(),
        };
        let search = [("search", state.search.clone())];
        // The words say what found nothing, and each way out clears one cause.
        match (searching, filtered) {
            (true, true) => Empty {
                heading: cx
                    .i18n
                    .get(cx.lang, "Nothing matches “:search” with these filters", &search),
                description: text("Try other words or values, or clear the search or the filters."),
                searching: true,
                clears: vec![clear_search(), clear_filters()],
            },
            (true, false) => Empty {
                heading: cx.i18n.get(cx.lang, "Nothing matches “:search”", &search),
                description: text("Try other words, or clear the search."),
                searching: true,
                clears: vec![clear_search()],
            },
            (false, true) => Empty {
                heading: text("Nothing matches these filters"),
                description: text("Try other values, or clear the filters."),
                searching: true,
                clears: vec![clear_filters()],
            },
            (false, false) => {
                let model = cx.plural.to_lowercase();
                Empty {
                    heading: cx.i18n.get(cx.lang, "No :model yet", &[("model", model)]),
                    description: text("Records appear here as soon as they are created."),
                    searching: false,
                    clears: Vec::new(),
                }
            }
        }
    });
    let filters = shape
        .filters()
        .filter_map(|filter| {
            // A relation's filter only for those who see its related resource.
            let relation = related.filters.get(filter.name);
            if filter.relation.is_some() && relation.is_none() {
                return None;
            }
            Some(filter_view(shape, filter, relation, state, cx, &names, &formats))
        })
        .collect();

    let content = shape.table.action_content.unwrap_or(cx.panel.action_content);
    TableView {
        columns: headers,
        groups: arranged.group_row(&names),
        manager: arranged.manager(&names),
        searchable: columns.iter().any(|column| shape.is_searched(column)),
        search: state.search.clone(),
        search_trigger: shape
            .table
            .search_on
            .search(shape.table.search_debounce.unwrap_or(cx.debounce)),
        keep: keeps(state, "search"),
        per_page_keep: keeps(state, "per_page"),
        filters,
        clear_filters_url: filtered.then_some(clear_filters_url),
        here_url: state.url(cx.here),
        export_url: shape.table.export.then(|| {
            ListState {
                page: 1,
                per_page: None,
                ..state.clone()
            }
            .url(&format!("{}/export", cx.url))
        }),
        selectable: rights.iter().any(|rights| rights.selectable),
        bulk_actions: bulk_actions.to_vec(),
        has_actions: rights
            .iter()
            .any(|rights| rights.edit || rights.view || !rights.actions.is_empty()),
        row_menu: false,
        row_actions: match shape.table.row_actions.or(cx.panel.row_actions) {
            None => None,
            Some(RowActions::Menu) => Some("menu"),
            Some(RowActions::Inline) => Some("inline"),
            Some(RowActions::FirstInline(_)) => Some("first"),
        },
        first_inline: match shape.table.row_actions.or(cx.panel.row_actions) {
            Some(RowActions::FirstInline(first)) => first,
            _ => 0,
        },
        labelled: content != ButtonContent::Icon,
        label_only: content == ButtonContent::Label,
        empty,
        pagination: (!rows.is_empty() || page.number > 1).then(|| pagination(shape.table, page, state, cx, &formats)),
        rows,
    }
}

/// The address of the record with this key's own page, in the table at `table`; none for a
/// key that is a word of the table's own pages, whose page the record can't have.
pub(crate) fn view_url(table: &str, key: &str) -> Option<String> {
    (!matches!(key, "create" | "export")).then(|| format!("{table}/{}", encode_segment(key)))
}

/// Where a related record's title leads: its own page when the user may open it, else its
/// form when they may change it.
pub(crate) fn record_url(table: &str, record: &Titled) -> Option<String> {
    if record.view
        && let Some(url) = view_url(table, &record.key)
    {
        return Some(url);
    }
    record
        .edit
        .then(|| format!("{table}/{}/edit", encode_segment(&record.key)))
}

/// The cell of a relation's column: the related record's title or shown value, leading to its
/// form when the user may change it, or "Hidden" when the user doesn't see it.
fn titled<M>(
    column: &ColumnSpec<M>,
    model: &M,
    titles: &ColumnTitles<'_>,
    cells: &CellContext<'_>,
    cx: &ViewContext<'_>,
) -> Cell {
    let mut cell = cell::cell(column, model, cells);
    let Some(value) = cell::read(column.read.value(model)).1 else {
        return cell;
    };
    let found = match titles {
        ColumnTitles::Hidden => None,
        ColumnTitles::Shown { records, link, look } => records.get(&value.plain()).map(|record| (record, link, look)),
    };
    let Some((record, link, look)) = found else {
        cell.text = cx.i18n.get(cx.lang, "Hidden", &[]);
        cell.placeholder = true;
        cell.empty = false;
        cell.copy = None;
        return cell;
    };
    let shown = column.relation.as_ref().and_then(|relation| relation.show);
    match (shown.and_then(|show| record.values.get(show)), look) {
        (Some(value), Some(look)) => {
            let url = cell.url.take();
            cell = cell::related(column, column.look().over(*look), value.clone(), model, cells);
            cell.url = url;
        }
        _ => {
            cell.text = cell::limited(record.title.clone(), column.limit);
            if cell.copy.is_some() {
                cell.copy = Some(record.title.clone());
            }
        }
    }
    if cell.url.is_none() && !cell.placeholder {
        cell.url = record_url(link, record);
    }
    cell
}

/// The cell of a to-many column: a count or another value, or the related records' titles,
/// a few of them and how many more, with the rest named where the pointer rests. "Hidden" when
/// the user doesn't see the related resource.
fn to_many<M>(
    column: &ColumnSpec<M>,
    model: &M,
    value: Option<&ManyCell>,
    titles: Option<&ColumnTitles<'_>>,
    cells: &CellContext<'_>,
    cx: &ViewContext<'_>,
) -> Cell {
    let hidden = || {
        let mut cell = cell::related(column, column.look(), db::Value::Text(None), model, cells);
        cell.text = cx.i18n.get(cx.lang, "Hidden", &[]);
        cell.empty = false;
        cell
    };
    match value {
        None => hidden(),
        Some(ManyCell::Value(value)) => cell::related(column, column.look(), value.clone(), model, cells),
        Some(ManyCell::Titles { keys, total }) => {
            let Some(ColumnTitles::Shown { records, link, .. }) = titles else {
                return hidden();
            };
            let found: Vec<&Titled> = keys
                .iter()
                .filter_map(|key| records.get(&ManyCell::plain(key)))
                .collect();
            let names: Vec<&str> = found.iter().map(|record| record.title.as_str()).collect();
            let mut cell = cell::related(column, column.look(), db::Value::Text(None), model, cells);
            cell.items = found
                .iter()
                .map(|record| cell::CellItem {
                    title: record.title.clone(),
                    url: record_url(link, record),
                })
                .collect();
            let most = match column.many.as_ref().map(|many| many.shows) {
                Some(super::Many::Titles(most)) => usize::from(most),
                _ => names.len(),
            };
            if names.is_empty() {
                return cell;
            }
            let shown = names.len().min(most);
            let text = names[..shown].join(", ");
            let more = usize::try_from(*total).unwrap_or(usize::MAX).saturating_sub(shown);
            if more > 0 {
                cell.more = Some(cx.i18n.get(cx.lang, "+:count", &[("count", more.to_string())]));
                // Every name, so a shown name its column cuts short can be read too.
                let mut all = names.join(", ");
                let unread = usize::try_from(*total)
                    .unwrap_or(usize::MAX)
                    .saturating_sub(names.len());
                let expandable = column.many.as_ref().is_some_and(|many| many.expandable) && cell.url.is_none();
                if expandable {
                    if unread > 0 {
                        let rest = cx
                            .i18n
                            .get(cx.lang, "and :count more", &[("count", unread.to_string())]);
                        all = format!("{all} {rest}");
                    }
                    cell.all = Some(all);
                } else {
                    if unread > 0 {
                        all.push_str(", …");
                    }
                    cell.tooltip = Some(all);
                }
            }
            cell.text = text;
            cell.placeholder = false;
            cell.empty = false;
            cell
        }
    }
}

fn pagination<M: Model>(
    table: &Table<M>,
    page: &Page<M>,
    state: &ListState,
    cx: &ViewContext<'_>,
    formats: &Formats,
) -> Pagination {
    let url = |number: u64| state.with_page(number).url(cx.here);
    let (i18n, lang) = (cx.i18n, cx.lang);
    let number = |value: u64| formats.number(to_f64(value), 0);
    let first = (page.number - 1).saturating_mul(page.per_page).saturating_add(1);
    let last = first.saturating_add(page.rows.len() as u64).saturating_sub(1);
    let range = [("first", number(first)), ("last", number(last))];
    let last_page = page.total.map(|total| total.div_ceil(page.per_page).max(1));
    let (sizes, _) = page_sizes(table, cx.panel);
    let extreme = table.extreme_links.unwrap_or(cx.panel.extreme_page_links);

    let overview = match page.total {
        Some(total) => {
            let mut args = range.to_vec();
            args.push(("total", number(total)));
            i18n.get(lang, "Showing :first to :last of :total results", &args)
        }
        None => i18n.get(lang, "Showing :first to :last", &range),
    };
    Pagination {
        total: page.total,
        overview,
        per_page_choices: sizes
            .iter()
            .map(|size| Choice {
                value: size_text(*size),
                label: if *size == ALL_ROWS {
                    i18n.get(lang, "All", &[])
                } else {
                    formats.number(to_f64(*size), 0)
                },
                icon: None,
                color: None,
                edit: None,
            })
            .collect(),
        page_options: sizes,
        per_page_value: size_text(page.per_page),
        first_url: (extreme && page.number > 1).then(|| url(1)),
        previous_url: (page.number > 1).then(|| url(page.number - 1)),
        next_url: page.has_more.then(|| url(page.number.saturating_add(1))),
        last_url: last_page.filter(|last| extreme && page.number < *last).map(url),
        pages: last_page.map_or_else(Vec::new, |last_page| {
            page_window(page.number, last_page)
                .into_iter()
                .map(|slot| match slot {
                    Some(number) => PageLink {
                        number,
                        url: url(number),
                        current: number == page.number,
                        gap: false,
                    },
                    None => PageLink {
                        number: 0,
                        url: String::new(),
                        current: false,
                        gap: true,
                    },
                })
                .collect()
        }),
        scroll_to_top: false,
    }
}

/// Counts shown to people fit a float exactly far beyond any table's size.
#[allow(clippy::cast_precision_loss)]
fn to_f64(value: u64) -> f64 {
    value as f64
}

/// The page numbers to offer: the first, the last, and two each side of the current one, with
/// `None` where pages are left out. Up to seven pages are all shown.
fn page_window(current: u64, last: u64) -> Vec<Option<u64>> {
    if last <= 7 {
        return (1..=last).map(Some).collect();
    }
    let from = current.saturating_sub(2).max(2);
    let to = current.saturating_add(2).min(last - 1);
    let mut pages = vec![Some(1)];
    if from > 2 {
        pages.push(None);
    }
    pages.extend((from..=to).map(Some));
    if to < last - 1 {
        pages.push(None);
    }
    pages.push(Some(last));
    pages
}

/// Splits each row's actions of a table, as JSON, between buttons beside edit (`inline`) and
/// the row's menu (`menu`), as the table and each action say; delete is always the last of
/// either. Without a placement, a row shows a lone action with an icon as a button, unless a
/// row of the table needs a menu: then every row puts them there. `row_menu` says whether any
/// row has a menu, `row_edit` whether any row may be edited.
///
/// An action keeps its place across the rows: `FirstInline(n)` counts the table's actions, not
/// the row's, and each row's `slots` hold one entry per button any row shows beside edit, the
/// row's own action or, when the row doesn't offer it, that action marked `empty`, so the
/// buttons of every row line up.
pub(crate) fn place_row_actions(table: &mut serde_json::Value) {
    let mode = table["row_actions"].as_str().map(str::to_owned);
    let first = usize::try_from(table["first_inline"].as_u64().unwrap_or(0)).unwrap_or(0);
    let free = |action: &serde_json::Value| action["shown"].is_null();
    let is_delete = |action: &serde_json::Value| action["delete"].as_bool().unwrap_or(false);
    let rows: Vec<serde_json::Value> = table["rows"].as_array().cloned().unwrap_or_default();
    let crowded = rows.iter().any(|row| {
        let free: Vec<&serde_json::Value> = row["actions"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|action| free(action))
            .collect();
        free.len() > 1 || free.iter().any(|action| action["icon"].is_null())
    });
    // Every action of the page's rows once, in the order the rows have them, delete last.
    let mut order: Vec<serde_json::Value> = Vec::new();
    for row in &rows {
        let mut after: Option<usize> = None;
        for action in row["actions"].as_array().into_iter().flatten() {
            match order.iter().position(|known| known["url"] == action["url"]) {
                Some(at) => after = Some(at),
                None => {
                    let at = after.map_or(0, |at| at + 1);
                    order.insert(at, action.clone());
                    after = Some(at);
                }
            }
        }
    }
    order.sort_by_key(|action| is_delete(action));
    let mut free_seen = 0;
    let beside: Vec<bool> = order
        .iter()
        .map(|action| match action["shown"].as_str() {
            Some("inline") => true,
            Some(_) => false,
            None => {
                free_seen += 1;
                match mode.as_deref() {
                    Some("inline") => true,
                    Some("menu") => false,
                    Some(_) => free_seen <= first,
                    None => !crowded,
                }
            }
        })
        .collect();
    let mut any_menu = false;
    let mut any_edit = false;
    let mut any_view = false;
    for row in table["rows"].as_array_mut().into_iter().flatten() {
        let actions = row["actions"].as_array().cloned().unwrap_or_default();
        let (mut inline, mut menu, mut slots) = (Vec::new(), Vec::new(), Vec::new());
        for (action, beside) in order.iter().zip(&beside) {
            let own = actions.iter().find(|own| own["url"] == action["url"]);
            match (own, beside) {
                (Some(own), true) => {
                    inline.push(own.clone());
                    let mut slot = own.clone();
                    slot["empty"] = serde_json::Value::Bool(false);
                    slots.push(slot);
                }
                (Some(own), false) => menu.push(own.clone()),
                (None, true) => {
                    let mut empty = action.clone();
                    empty["empty"] = serde_json::Value::Bool(true);
                    slots.push(empty);
                }
                (None, false) => {}
            }
        }
        any_menu |= !menu.is_empty();
        any_edit |= row["editable"].as_bool().unwrap_or(false);
        any_view |= row["view_url"].is_string();
        row["inline"] = serde_json::Value::Array(inline);
        row["menu"] = serde_json::Value::Array(menu);
        row["slots"] = serde_json::Value::Array(slots);
    }
    table["row_menu"] = serde_json::Value::Bool(any_menu);
    table["row_edit"] = serde_json::Value::Bool(any_edit);
    table["row_view"] = serde_json::Value::Bool(any_view);
}

/// Whether a column's own width also caps it: a named width or a length in px or rem.
fn fixed_width(width: Width) -> bool {
    matches!(width, Width::Narrow | Width::Medium | Width::Wide)
        || width.length().is_some_and(|length| !length.is_percent())
}

#[cfg(test)]
mod tests {
    use super::{Direction, ListParams, ListState, page_window};

    fn params(search: &str, sort: &str, page: &str, per_page: &str) -> ListParams {
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        ListParams {
            search: some(search),
            sort: some(sort),
            page: some(page),
            per_page: some(per_page),
        }
    }

    #[test]
    fn broken_values_fall_back_instead_of_failing() {
        let state = ListState::parse(&params("  rope  ", "-price", "0", "5000"), None);
        assert_eq!(state.search, "rope");
        assert_eq!(state.sort, Some(("price".into(), Direction::Descending)));
        assert_eq!(state.page, 1, "there is no page 0");
        assert_eq!(state.per_page, None, "no page holds 5000 rows");
        let all = ListState::parse(&params("", "", "1", "all"), None);
        assert_eq!(all.per_page, Some(super::ALL_ROWS));
        assert!(all.url("/t").contains("per_page=all"), "{}", all.url("/t"));
        assert_eq!(
            ListState::parse(&params("", "", "abc", "-5"), None),
            ListState {
                page: 1,
                ..ListState::default()
            }
        );
    }

    #[test]
    fn the_address_leaves_out_what_is_default() {
        let base = "/admin/products";
        assert_eq!(ListState::parse(&params("", "", "", ""), None).url(base), base);
        assert_eq!(
            ListState::parse(&params("rope & chain", "-price", "3", "50"), None).url(base),
            "/admin/products?search=rope+%26+chain&sort=-price&per_page=50&page=3"
        );
        assert_eq!(
            ListState::parse(&params("якір", "", "", ""), None).url(base),
            "/admin/products?search=%D1%8F%D0%BA%D1%96%D1%80"
        );
    }

    #[test]
    fn a_key_stays_one_segment_of_a_path() {
        use super::encode_segment;
        assert_eq!(encode_segment("12"), "12");
        assert_eq!(encode_segment("a/b?c#d%e f"), "a%2Fb%3Fc%23d%25e%20f");
        assert_eq!(encode_segment("якір"), "%D1%8F%D0%BA%D1%96%D1%80");
        assert_eq!(encode_segment(".."), "%2E%2E");
        assert_eq!(encode_segment("v1.2"), "v1.2");
    }

    #[test]
    fn page_numbers_keep_the_ends_and_the_neighbours() {
        let numbers = |current, last| -> String {
            page_window(current, last)
                .iter()
                .map(|slot| slot.map_or_else(|| "…".to_owned(), |number| number.to_string()))
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(numbers(1, 1), "1");
        assert_eq!(numbers(3, 7), "1 2 3 4 5 6 7");
        assert_eq!(numbers(1, 20), "1 2 3 … 20");
        assert_eq!(numbers(10, 20), "1 … 8 9 10 11 12 … 20");
        assert_eq!(numbers(20, 20), "1 … 18 19 20");
        assert_eq!(numbers(4, 20), "1 2 3 4 5 6 … 20");
    }
}

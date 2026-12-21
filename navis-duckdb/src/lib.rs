//! Navis tables over DuckDB: a [`TableData`] whose rows are a DuckDB query answers its
//! [`TableAsk`] with [`rows`] and [`count`], which add the search, the filters, the tab, the sort,
//! the footers and the page to the query and run it through
//! [`laravel-duckdb`](https://docs.rs/laravel-duckdb).
//!
//! ```ignore
//! use laravel_duckdb as duck;
//! use navis::{CanFilter, CanGroup, CanSearch, CanSort, CanTab, CanTotal, Rows, Table, TableAsk, TableData};
//! use navis_duckdb::Sql;
//!
//! #[derive(Clone, Debug, duck::FromRow, navis::TableRow)]
//! pub struct Trace {
//!     #[table_row(key)]
//!     pub id: String,
//!     pub path: String,
//!     pub status: i32,
//!     pub took_ms: f64,
//!     pub started_at: laravel::time::Timestamp,
//! }
//!
//! pub struct Traces;
//!
//! #[navis::table_data]
//! impl TableData for Traces {
//!     type Row = Trace;
//!     type Narrow = Sql;
//!
//!     fn table(table: Table<Traces>) -> Table<Traces> {
//!         table
//!             .column(Trace::path).searchable()
//!             .column(Trace::status).sortable()
//!             .column(Trace::took_ms).sortable().footer_avg()
//!             .column(Trace::started_at).sortable()
//!             .filter(Trace::status)
//!             .tab("Errors", "status >= 500")
//!     }
//!
//!     async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
//!         navis_duckdb::rows(&ask, "SELECT * FROM traces").await
//!     }
//!
//!     async fn count(&self, ask: TableAsk<'_, Self>) -> navis::Result<Option<u64>> {
//!         navis_duckdb::count(&ask, "SELECT * FROM traces").await.map(Some)
//!     }
//! }
//!
//! impl CanSearch for Traces {}
//! impl CanSort for Traces {}
//! impl CanFilter for Traces {}
//! impl CanTab for Traces {}
//! impl CanTotal for Traces {}
//! impl CanGroup for Traces {}
//! ```
//!
//! The rows come out as a resource's list shows the same address: text searched whatever its
//! case, whole numbers equal to the search, an enum's values by their words; every built-in
//! filter, ranges of days on the panel's clock; empty values last whichever way the rows are
//! sorted, and equal ones by their keys. Every value goes to DuckDB as a bound parameter, and
//! every column name is one of the row's own fields, quoted, never one from the address.

use std::fmt;
use std::sync::Arc;

use laravel::db::Value;
use laravel::time::tz::TimeZone;
use laravel_duckdb::{self as duck, Encode, FromRow, QueryBuilder};
use navis::{
    CanFilter, CanGroup, CanSearch, CanSort, CanTab, CanTotal, Direction, FilterValue, Rows, TableAsk, TableData,
    TableFooter, TableRow,
};

/// SQL written in the code, with values bound to it: the query a table's rows come from, and
/// what a [tab](navis::Table::tab) keeps, a condition on the query's columns.
///
/// ```ignore
/// Sql::new("SELECT * FROM traces WHERE tenant_id = ").bind(tenant_id)
/// table.tab("Errors", "status >= 500")
/// ```
///
/// The text is `&'static str`, written in the code, so a value from a request can't become SQL:
/// such a value goes through [`bind`](Self::bind).
#[derive(Clone, Default)]
pub struct Sql {
    pieces: Vec<Piece>,
}

#[derive(Clone)]
enum Piece {
    Text(&'static str),
    Bound(Arc<dyn Fn(&mut QueryBuilder) + Send + Sync>),
}

impl Sql {
    /// SQL text written in the code.
    #[must_use]
    pub fn new(sql: &'static str) -> Self {
        Self {
            pieces: vec![Piece::Text(sql)],
        }
    }

    /// Adds `sql`, text written in the code, as it is.
    #[must_use]
    pub fn push(mut self, sql: &'static str) -> Self {
        self.pieces.push(Piece::Text(sql));
        self
    }

    /// Adds a parameter bound to `value`, with the types `laravel_duckdb::query!` binds.
    #[must_use]
    pub fn bind(mut self, value: impl Encode + Send + Sync + 'static) -> Self {
        self.pieces.push(Piece::Bound(Arc::new(move |query: &mut QueryBuilder| {
            query.push_bind(&value);
        })));
        self
    }

    /// Writes the SQL and its bindings into `query`.
    fn write(&self, query: &mut QueryBuilder) {
        for piece in &self.pieces {
            match piece {
                Piece::Text(sql) => {
                    query.push(sql);
                }
                Piece::Bound(bind) => bind(query),
            }
        }
    }
}

impl From<&'static str> for Sql {
    fn from(sql: &'static str) -> Self {
        Self::new(sql)
    }
}

/// Shows the SQL with a `?` for each value, which may be a secret.
impl fmt::Debug for Sql {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sql: String = self
            .pieces
            .iter()
            .map(|piece| match piece {
                Piece::Text(sql) => sql,
                Piece::Bound(_) => "?",
            })
            .collect();
        f.debug_tuple("Sql").field(&sql).finish()
    }
}

/// The page of rows `ask` asks for, read from the rows of `base`, a query of the row's columns:
/// those found, in order, with their footers, counted when the table counts.
///
/// `base` is wrapped as a subquery, `SELECT * FROM (base)`, so it may be any `SELECT` without a
/// closing `;`. It runs on the default connection.
///
/// # Errors
///
/// When DuckDB fails a query, or a row doesn't read as `S::Row`.
pub async fn rows<S>(ask: &TableAsk<'_, S>, base: impl Into<Sql>) -> navis::Result<Rows<S::Row>>
where
    S: TableData<Narrow = Sql> + CanSearch + CanSort + CanFilter + CanTab + CanTotal + CanGroup,
    S::Row: FromRow,
{
    let base = base.into();
    let asked = Asked::of(ask);
    let order = order::<S::Row>(ask.sort(), ask.group_order());
    let footers = ask.footers();
    let Some(columns) = Columns::of::<S::Row>(&base).await? else {
        let empty = footers
            .iter()
            .map(|(column, footer)| (*column, *footer, nothing(*footer)));
        let rows = if ask.counts() {
            Rows::counted(Vec::new(), 0)
        } else {
            Rows::more(Vec::new(), false)
        };
        return Ok(rows.with_footers(empty));
    };

    let mut totals = None;
    if ask.counts() || !footers.is_empty() {
        let mut query = QueryBuilder::new("SELECT count(*)");
        for (column, footer) in footers {
            query.push(", ");
            aggregate(&mut query, column, *footer, &columns)?;
        }
        narrowed(&mut query, &base, &asked, &columns)?;
        totals = query.build().select_one().await?;
    }

    let mut query = QueryBuilder::new("SELECT *");
    narrowed(&mut query, &base, &asked, &columns)?;
    query.push(" ORDER BY ");
    for (at, (column, direction)) in order.iter().enumerate() {
        if at > 0 {
            query.push(", ");
        }
        query.push_column(column, &columns.names)?;
        query.push(match direction {
            Direction::Ascending => " ASC NULLS LAST",
            Direction::Descending => " DESC NULLS LAST",
        });
    }
    let more = !ask.counts();
    query
        .push(" LIMIT ")
        .push_bind(ask.limit().saturating_add(u64::from(more)))
        .push(" OFFSET ")
        .push_bind(ask.offset());
    let mut page: Vec<S::Row> = query.build().select_as().await?;

    let found: Vec<_> = match &totals {
        Some(totals) => footers
            .iter()
            .enumerate()
            .map(|(at, (column, footer))| {
                Ok((
                    *column,
                    *footer,
                    footer_value(totals, at + 1, *footer, columns.kind(column))?,
                ))
            })
            .collect::<duck::Result<_>>()?,
        None => Vec::new(),
    };
    let rows = if more {
        let has_more = page.len() as u64 > ask.limit();
        page.truncate(usize::try_from(ask.limit()).unwrap_or(usize::MAX));
        Rows::more(page, has_more)
    } else {
        let total = match &totals {
            Some(totals) => totals.try_get::<i64>(0)?,
            None => 0,
        };
        Rows::counted(page, u64::try_from(total).unwrap_or(0))
    };
    Ok(rows.with_footers(found))
}

/// How many of the rows of `base` `ask` finds: the number of a [tab](navis::Table::tab).
///
/// # Errors
///
/// When DuckDB fails a query, or a row doesn't read as `S::Row`.
pub async fn count<S>(ask: &TableAsk<'_, S>, base: impl Into<Sql>) -> navis::Result<u64>
where
    S: TableData<Narrow = Sql> + CanSearch + CanFilter + CanTab,
    S::Row: FromRow,
{
    let base = base.into();
    let asked = Asked::of(ask);
    let Some(columns) = Columns::of::<S::Row>(&base).await? else {
        return Ok(0);
    };
    let mut query = QueryBuilder::new("SELECT count(*)");
    narrowed(&mut query, &base, &asked, &columns)?;
    let total = query.build().scalar::<i64>().await?.unwrap_or(0);
    Ok(u64::try_from(total).unwrap_or(0))
}

/// What of a [`TableAsk`] narrows the rows: the search, the filters and the tab.
struct Asked<'a> {
    search: Option<&'a str>,
    searched: Vec<(&'a str, Option<&'a [&'static str]>)>,
    filters: &'a [(&'a str, FilterValue<Value<'static>>)],
    tab: Option<&'a Sql>,
    zone: &'a TimeZone,
}

impl<'a> Asked<'a> {
    fn of<S>(ask: &'a TableAsk<'_, S>) -> Self
    where
        S: TableData<Narrow = Sql> + CanSearch + CanFilter + CanTab,
    {
        Self {
            search: ask.search(),
            searched: ask.searched().collect(),
            filters: ask.filters(),
            tab: ask.tab(),
            zone: ask.zone(),
        }
    }
}

/// What a column holds, as a row's value of it tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Text,
    Integer,
    Number,
    Boolean,
    Date,
    Time,
    DateTime,
    Moment,
    Other,
}

impl Kind {
    fn of(value: &Value<'_>) -> Self {
        match value {
            Value::Text(_) | Value::Ulid(_) => Self::Text,
            Value::SmallInteger(_) | Value::Integer(_) | Value::BigInteger(_) | Value::UnsignedInteger(_) => {
                Self::Integer
            }
            Value::Real(_) | Value::Double(_) | Value::Decimal(_) => Self::Number,
            Value::Boolean(_) => Self::Boolean,
            Value::Date(_) => Self::Date,
            Value::Time(_) => Self::Time,
            Value::DateTime(_) => Self::DateTime,
            Value::Timestamp(_) => Self::Moment,
            _ => Self::Other,
        }
    }
}

/// The row's columns: their names, the only ones a query names, and what each holds.
struct Columns {
    names: Vec<&'static str>,
    kinds: Vec<Kind>,
}

impl Columns {
    /// The columns of `R`, what each holds read from one row of `base`; `None` when `base` has no
    /// rows, so nothing is found whatever is asked.
    async fn of<R: TableRow + FromRow>(base: &Sql) -> duck::Result<Option<Self>> {
        let mut query = QueryBuilder::new("SELECT * FROM (");
        base.write(&mut query);
        query.push(") AS navis_rows LIMIT 1");
        let Some(row) = query.build().select_one_as::<R>().await? else {
            return Ok(None);
        };
        Ok(Some(Self {
            names: R::columns().iter().map(|field| field.name).collect(),
            kinds: R::columns()
                .iter()
                .map(|field| Kind::of(&(field.value)(&row)))
                .collect(),
        }))
    }

    fn kind(&self, column: &str) -> Kind {
        self.names
            .iter()
            .position(|name| *name == column)
            .map_or(Kind::Other, |at| self.kinds[at])
    }
}

/// The order `sort` and `group` ask for, as a resource's list goes: by the group first, then by
/// the column sorted by, then by the key; by the key alone, the largest first, with no sort.
fn order<R: TableRow>(sort: Option<(&str, Direction)>, group: Option<(&str, Direction)>) -> Vec<(String, Direction)> {
    let key = R::key_name();
    let (sorted, direction) = sort.unwrap_or((key, Direction::Descending));
    let mut order: Vec<(String, Direction)> = group
        .into_iter()
        .map(|(column, direction)| (column.to_owned(), direction))
        .collect();
    order.push((sorted.to_owned(), direction));
    if sorted != key {
        order.push((key.to_owned(), Direction::Ascending));
    }
    order
}

/// Adds ` FROM (base) WHERE ..` to `query`: the rows of `base` that `asked` keeps.
fn narrowed(query: &mut QueryBuilder, base: &Sql, asked: &Asked<'_>, columns: &Columns) -> duck::Result<()> {
    query.push(" FROM (");
    base.write(query);
    query.push(") AS navis_rows WHERE true");
    if let Some(tab) = asked.tab {
        query.push(" AND (");
        tab.write(query);
        query.push(")");
    }
    if let Some(term) = asked.search {
        query.push(" AND (false");
        for (column, words) in &asked.searched {
            searched(query, column, *words, term, columns)?;
        }
        query.push(")");
    }
    for (column, value) in asked.filters {
        query.push(" AND ");
        filtered(query, column, value, columns, asked.zone)?;
    }
    Ok(())
}

/// Adds ` OR ..`, finding `term` in `column`, to `query`: an enum's values among `words`, text
/// holding it whatever its case, a whole number equal to it. Nothing for a column that finds
/// nothing.
fn searched(
    query: &mut QueryBuilder,
    column: &str,
    words: Option<&[&'static str]>,
    term: &str,
    columns: &Columns,
) -> duck::Result<()> {
    match (words, columns.kind(column)) {
        (Some([]), _) => {}
        (Some(words), _) => {
            query.push(" OR ").push_column(column, &columns.names)?;
            query.push(" IN (").push_bind_list(words.iter().copied()).push(")");
        }
        (None, Kind::Text) => {
            query.push(" OR ").push_column(column, &columns.names)?;
            query.push(" ILIKE ").push_bind(holding(term)).push(" ESCAPE '\\'");
        }
        (None, Kind::Integer) => {
            if let Ok(number) = term.parse::<i64>() {
                query.push(" OR ").push_column(column, &columns.names)?;
                query.push(" = ").push_bind(number);
            }
        }
        (None, _) => {}
    }
    Ok(())
}

/// Adds the condition of the filter of `column`, keeping `kept`, to `query`. An empty value is
/// never kept, as SQL compares NULL with nothing.
fn filtered(
    query: &mut QueryBuilder,
    column: &str,
    kept: &FilterValue<Value<'static>>,
    columns: &Columns,
    zone: &TimeZone,
) -> duck::Result<()> {
    let kind = columns.kind(column);
    match kept {
        FilterValue::OneOf(values) if values.is_empty() => {
            query.push("false");
        }
        FilterValue::OneOf(values) => {
            query.push_column(column, &columns.names)?.push(" IN (");
            for (at, value) in values.iter().enumerate() {
                if at > 0 {
                    query.push(", ");
                }
                bind(query, value, kind, zone);
            }
            query.push(")");
        }
        FilterValue::Is(flag) => {
            query.push_column(column, &columns.names)?.push(" = ").push_bind(*flag);
        }
        FilterValue::Between { from, to } => {
            query.push("true");
            if let Some(from) = from {
                query.push(" AND ").push_column(column, &columns.names)?.push(" >= ");
                bind(query, from, kind, zone);
            }
            if let Some(to) = to {
                query.push(" AND ").push_column(column, &columns.names)?.push(" <= ");
                bind(query, to, kind, zone);
            }
        }
        FilterValue::Contains(text) => {
            query.push("CAST(").push_column(column, &columns.names)?;
            query
                .push(" AS VARCHAR) ILIKE ")
                .push_bind(holding(text))
                .push(" ESCAPE '\\'");
        }
    }
    Ok(())
}

/// A pattern of `ILIKE .. ESCAPE '\'` finding `text` anywhere, its `%` and `_` as themselves.
fn holding(text: &str) -> String {
    let escaped = text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    format!("%{escaped}%")
}

/// Binds `value`, a filter's end, compared with a column holding `kind`: a moment compared with a
/// date-time without a zone as the clock of `zone` shows it.
fn bind(query: &mut QueryBuilder, value: &Value<'static>, kind: Kind, zone: &TimeZone) {
    match value {
        Value::Timestamp(Some(moment)) if kind == Kind::DateTime => query.push_bind(zone.to_datetime(*moment)),
        Value::Boolean(value) => query.push_bind(*value),
        Value::SmallInteger(value) => query.push_bind(*value),
        Value::Integer(value) => query.push_bind(*value),
        Value::BigInteger(value) => query.push_bind(*value),
        Value::UnsignedInteger(value) => query.push_bind(*value),
        Value::Real(value) => query.push_bind(*value),
        Value::Double(value) => query.push_bind(*value),
        Value::Text(value) => query.push_bind(value.as_deref()),
        Value::Binary(value) => query.push_bind(value.as_deref()),
        Value::Date(value) => query.push_bind(*value),
        Value::Time(value) => query.push_bind(*value),
        Value::DateTime(value) => query.push_bind(*value),
        Value::Timestamp(value) => query.push_bind(*value),
        Value::Decimal(value) => query.push_bind(value.as_ref().map(ToString::to_string)),
        Value::Uuid(value) => query.push_bind(value.as_ref().map(ToString::to_string)),
        Value::Ulid(value) => query.push_bind(value.as_ref().map(ToString::to_string)),
        Value::Json(value) => query.push_bind(value.as_ref().and_then(|json| serde_json::to_string(json).ok())),
        Value::Vector(value) => query.push_bind(value.as_deref().map(<[f32]>::to_vec)),
        // A kind of value newer than this code: it keeps nothing.
        _ => query.push_bind(Option::<i64>::None),
    };
}

/// Adds what `footer` works out of `column` to `query`'s selection.
fn aggregate(query: &mut QueryBuilder, column: &str, footer: TableFooter, columns: &Columns) -> duck::Result<()> {
    let function = match footer {
        TableFooter::Sum => "sum(",
        TableFooter::Average => "avg(",
        TableFooter::Smallest => "min(",
        TableFooter::Largest => "max(",
        TableFooter::Count => "count(",
        TableFooter::Yes => "count(*) FILTER (WHERE ",
        // A footer newer than this code: it comes to nothing.
        _ => {
            query.push("NULL");
            return Ok(());
        }
    };
    query.push(function).push_column(column, &columns.names)?.push(")");
    Ok(())
}

/// What `footer` came to, at `at` in `totals`, for a column holding `kind`: as a resource's list
/// gives it, a sum of nothing a whole zero.
fn footer_value(totals: &duck::Row, at: usize, footer: TableFooter, kind: Kind) -> duck::Result<Value<'static>> {
    Ok(match footer {
        TableFooter::Sum => match kind {
            Kind::Integer => {
                let sum = totals.try_get::<Option<i128>>(at)?.unwrap_or(0);
                Value::BigInteger(Some(i64::try_from(sum).unwrap_or(i64::MAX)))
            }
            _ => totals
                .try_get::<Option<f64>>(at)?
                .map_or(Value::BigInteger(Some(0)), |sum| Value::Double(Some(sum))),
        },
        TableFooter::Average => Value::Double(totals.try_get(at)?),
        TableFooter::Smallest | TableFooter::Largest => extreme(totals, at, kind)?,
        TableFooter::Count | TableFooter::Yes => Value::BigInteger(Some(totals.try_get(at)?)),
        _ => Value::Double(None),
    })
}

/// The smallest or the largest value of a column holding `kind`, at `at` in `totals`.
fn extreme(totals: &duck::Row, at: usize, kind: Kind) -> duck::Result<Value<'static>> {
    let value = match kind {
        Kind::Text => totals
            .try_get::<Option<String>>(at)?
            .map(|text| Value::Text(Some(text.into()))),
        Kind::Integer => totals
            .try_get::<Option<i64>>(at)?
            .map(|number| Value::BigInteger(Some(number))),
        Kind::Number => totals
            .try_get::<Option<f64>>(at)?
            .map(|number| Value::Double(Some(number))),
        Kind::Boolean => totals
            .try_get::<Option<bool>>(at)?
            .map(|flag| Value::Boolean(Some(flag))),
        Kind::Date => totals.try_get::<Option<_>>(at)?.map(|date| Value::Date(Some(date))),
        Kind::Time => totals.try_get::<Option<_>>(at)?.map(|time| Value::Time(Some(time))),
        Kind::DateTime => totals
            .try_get::<Option<_>>(at)?
            .map(|moment| Value::DateTime(Some(moment))),
        Kind::Moment => totals
            .try_get::<Option<_>>(at)?
            .map(|moment| Value::Timestamp(Some(moment))),
        Kind::Other => None,
    };
    Ok(value.unwrap_or(Value::Double(None)))
}

/// What `footer` comes to over no rows at all.
fn nothing(footer: TableFooter) -> Value<'static> {
    match footer {
        TableFooter::Sum | TableFooter::Count | TableFooter::Yes => Value::BigInteger(Some(0)),
        _ => Value::Double(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_finds_percent_and_underscore_as_themselves() {
        assert_eq!(holding("50%"), "%50\\%%");
        assert_eq!(holding("a_b\\c"), "%a\\_b\\\\c%");
    }

    #[test]
    fn sql_shows_its_text_but_not_its_values() {
        let sql = Sql::new("SELECT * FROM traces WHERE tenant = ")
            .bind("secret")
            .push(" AND true");
        assert_eq!(
            format!("{sql:?}"),
            "Sql(\"SELECT * FROM traces WHERE tenant = ? AND true\")"
        );
    }
}

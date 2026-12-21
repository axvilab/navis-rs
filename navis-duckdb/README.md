# navis-duckdb

A [Navis](https://github.com/axvilab/navis-rs) table over rows in DuckDB, read through
[laravel-duckdb](https://github.com/axvilab/laravel-duckdb-rs). The table searches, filters,
sorts, adds up, groups and pages its rows in SQL, in DuckDB itself, as a resource's list does over
its records.

## Install

```toml
[dependencies]
navis = "0.11"
navis-duckdb = "0.1"
laravel-duckdb = "0.4"
```

## A table of traces

The row derives both `duck::FromRow`, to be read from DuckDB, and `navis::TableRow`, to be shown.
`rows` and `count` take the query the rows come from:

```rust
#[navis::table_data]
impl TableData for Traces {
    type Row = Trace;
    type Narrow = Sql;

    fn table(table: Table<Traces>) -> Table<Traces> {
        table.column(Trace::path).searchable()
            .column(Trace::took_ms).sortable().footer_avg()
            .column(Trace::started_at).sortable()
            .filter(Trace::status)
            .tab("Errors", "status >= 500")
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        navis_duckdb::rows(&ask, "SELECT * FROM traces WHERE kind = 'request'").await
    }

    async fn count(&self, ask: TableAsk<'_, Self>) -> navis::Result<Option<u64>> {
        navis_duckdb::count(&ask, "SELECT * FROM traces WHERE kind = 'request'").await.map(Some)
    }
}
```

with `impl CanSearch for Traces {}` and the same for `CanSort`, `CanFilter`, `CanTab`, `CanTotal` and
`CanGroup`. A query with values binds them: `Sql::new("SELECT * FROM traces WHERE tenant_id = ").bind(id)`.

## What it does

- **Search**: text holding the search whatever its case (`ILIKE`), whole numbers equal to it, an
  enum's values by the words they show in.
- **Filters**: every built-in one; ranges with an open end, money in minor units, days counted on
  the panel's clock.
- **Sort**: by the column asked, empty values last whichever way, equal values by the key; by the
  key, the largest first, when nothing is asked. Groups first, when the rows are grouped.
- **Footers**: sum, average, range and counts, worked out with the total in one query.
- **Tabs**: a tab keeps an `Sql` condition on the query's columns.
- **Pages**: `LIMIT` and `OFFSET`; a table that doesn't count reads one row more to know whether
  another page follows.

Every value is bound as a parameter, and every column name is a field of the row, quoted; nothing
from the address becomes SQL. The query runs on laravel-duckdb's default connection.

## Moments and date-times

A `Timestamp` field reads a moment, which laravel-duckdb keeps in a `TIMESTAMP` column in UTC; a
`DateTime` field reads the clock time as written. A range of days keeps each as the panel's clock
counts days. A `TIMESTAMPTZ` column compares in DuckDB's own `TimeZone` setting, so keep it `UTC`
for such columns.

The guide, with tables over other rows beside it:
[Rows from elsewhere](https://github.com/axvilab/navis-rs/blob/main/docs/tables.md#rows-from-elsewhere).

## License

MIT or Apache-2.0, at your option.

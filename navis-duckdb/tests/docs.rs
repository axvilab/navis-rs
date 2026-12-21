//! The DuckDB code of "Rows from elsewhere" in `docs/tables.md`. It compiles here, the panel starts
//! with it, and the test of the guides in `navis/tests/docs.rs` finds the page's block in this file.
#![allow(dead_code)]

#[path = "../../navis/tests/support/mod.rs"]
mod support;

use laravel::time::Timestamp;
use laravel_duckdb as duck;
use navis::{CanFilter, CanGroup, CanSearch, CanSort, CanTab, CanTotal, Rows, Table, TableAsk, TableData};
use navis_duckdb::Sql;

#[derive(Clone, Debug, duck::FromRow, navis::TableRow)]
pub struct Trace {
    #[table_row(key)]
    pub id: String,
    pub path: String,
    pub status: i32,
    pub took_ms: f64,
    pub started_at: Timestamp,
}

#[derive(Default)]
pub struct Traces;

#[navis::table_data]
impl TableData for Traces {
    type Row = Trace;
    type Narrow = Sql;

    fn table(table: Table<Traces>) -> Table<Traces> {
        table
            .column(Trace::path)
            .searchable()
            .column(Trace::status)
            .sortable()
            .column(Trace::took_ms)
            .sortable()
            .footer_avg()
            .column(Trace::started_at)
            .since()
            .sortable()
            .filter(Trace::status)
            .tab("Errors", "status >= 500")
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        navis_duckdb::rows(&ask, "SELECT * FROM traces WHERE kind = 'request'").await
    }

    async fn count(&self, ask: TableAsk<'_, Self>) -> navis::Result<Option<u64>> {
        navis_duckdb::count(&ask, "SELECT * FROM traces WHERE kind = 'request'")
            .await
            .map(Some)
    }
}

impl CanSearch for Traces {}
impl CanSort for Traces {}
impl CanFilter for Traces {}
impl CanTab for Traces {}
impl CanTotal for Traces {}
impl CanGroup for Traces {}

/// A query with a value binds it.
fn of_site(site_id: i64) -> Sql {
    Sql::new("SELECT * FROM traces WHERE site_id = ").bind(site_id)
}

/// The panel starts with the guide's table: its columns, filters and tab pass the checks of the
/// start.
#[tokio::test]
async fn the_guides_table_starts_the_panel() -> laravel::Result<()> {
    let (_app, _admin, _customer) = support::app(support::sqlite()).await?;
    Ok(())
}

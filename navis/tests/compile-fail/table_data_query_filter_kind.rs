// A filter kind written only as a query can't filter rows of `TableData`.
#![allow(dead_code, unused_imports)]
use laravel::db::Builder;
use laravel::model::model;
use navis::kind::{FilterContext, FilterControl, FilterKind};
use navis::{Direction, Rows, Table, TableAsk, TableData};

#[model]
pub struct User {
    pub id: i64,
    pub name: String,
}

#[derive(Clone, Debug, navis::TableRow)]
pub struct Trace {
    #[table_row(key)]
    pub id: String,
    pub uri: String,
    pub status: i32,
    pub took_ms: f64,
}

pub struct Traces;

#[navis::table_data]
impl TableData for Traces {
    type Row = Trace;
    type Narrow = ();

    fn table(table: Table<Traces>) -> Table<Traces> {
        table
            .filter(Trace::status)
            .kind(LowStatus)
    }

    async fn rows(&self, _ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        Ok(Rows::more(Vec::new(), false))
    }
}

impl navis::CanFilter for Traces {}

/// Filters only through a query.
pub struct LowStatus;

impl FilterKind<i32> for LowStatus {
    type Chosen = bool;

    fn read(&self, text: &str) -> Option<bool> {
        (text == "yes").then_some(true)
    }

    fn write(&self, _chosen: &bool) -> String {
        "yes".to_owned()
    }

    fn condition(&self, column: laravel::db::Expr, _chosen: &bool, _cx: &FilterContext<'_>) -> Option<laravel::db::Condition> {
        Some(column.lt(300))
    }

    fn control(&self, _chosen: Option<&bool>, _cx: &FilterContext<'_>) -> FilterControl {
        FilterControl::text("")
    }

    fn chip(&self, _chosen: &bool, _cx: &FilterContext<'_>) -> String {
        "Low".to_owned()
    }
}

fn main() {}

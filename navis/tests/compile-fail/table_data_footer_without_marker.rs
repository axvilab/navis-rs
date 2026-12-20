// A table has footers only where its data works them out: `CanTotal`.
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
            .column(Trace::took_ms)
            .footer_sum()
    }

    async fn rows(&self, _ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        Ok(Rows::more(Vec::new(), false))
    }
}

fn main() {}

// A cell is saved through a resource's form, which rows of `TableData` don't have.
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
            .column(Trace::uri)
            .editable()
    }

    async fn rows(&self, _ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        Ok(Rows::more(Vec::new(), false))
    }
}

fn main() {}

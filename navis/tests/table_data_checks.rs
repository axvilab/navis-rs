//! The table of a `TableData` is built and checked at start, as a resource's is. In a binary of
//! its own: the table below stops every app built here.

mod support;

use navis::{Rows, Table, TableAsk, TableData};
use support::sqlite;

#[derive(Clone, Debug, navis::TableRow)]
pub struct Trace {
    #[table_row(key)]
    pub id: String,
    pub status: i32,
}

pub struct Traces;

#[navis::table_data]
impl TableData for Traces {
    type Row = Trace;
    type Narrow = ();

    fn table(table: Table<Traces>) -> Table<Traces> {
        table.column(Trace::status).column(Trace::status)
    }

    async fn rows(&self, _ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        Ok(Rows::more(Vec::new(), false))
    }
}

#[tokio::test]
#[should_panic(expected = "Navis: the table of `Trace` names the column `status` twice")]
async fn a_column_named_twice_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

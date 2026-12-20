//! A table of the application's own rows: the derived row and the table built at start.

mod support;

use laravel::db::Value;
use navis::{CanSort, Direction, Rows, Table, TableAsk, TableData, TableRow};
use support::sqlite;

#[derive(Clone, Debug, navis::TableRow)]
pub struct Trace {
    pub uri: String,
    #[table_row(key)]
    pub id: String,
    pub status: i32,
    pub took_ms: Option<f64>,
}

pub struct Traces;

#[navis::table_data]
impl TableData for Traces {
    type Row = Trace;
    type Narrow = ();

    fn table(table: Table<Traces>) -> Table<Traces> {
        table
            .column(Trace::status)
            .badge()
            .column(Trace::took_ms)
            .sortable()
            .default_sort(Trace::took_ms, Direction::Descending)
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        let _ = ask.sort();
        Ok(Rows::more(Vec::new(), false))
    }
}

impl CanSort for Traces {}

#[test]
fn a_derived_row_names_its_columns_and_its_key() {
    assert_eq!(Trace::NAME, "Trace");
    let names: Vec<&str> = Trace::columns().iter().map(|field| field.name).collect();
    assert_eq!(names, ["uri", "id", "status", "took_ms"]);
    assert_eq!(Trace::key_name(), "id");
    assert_eq!((Trace::status.name(), Trace::took_ms.name()), ("status", "took_ms"));
    let trace = Trace {
        uri: "/orders".to_owned(),
        id: "a1".to_owned(),
        status: 404,
        took_ms: None,
    };
    assert_eq!(trace.key(), "a1");
    let status = Trace::columns().iter().find(|field| field.name == "status").unwrap();
    assert_eq!((status.value)(&trace), Value::Integer(Some(404)));
}

#[tokio::test]
async fn the_panel_starts_with_a_table_of_its_own_rows() {
    support::app(sqlite()).await.unwrap();
}

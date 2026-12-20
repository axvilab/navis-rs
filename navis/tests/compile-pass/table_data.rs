// A table of the application's own rows, whose data does every part a table asks for.
#![allow(dead_code)]
use laravel::Enum;
use laravel::db::Value;
use laravel::time::Timestamp;
use navis::{
    CanFilter, CanGroup, CanSearch, CanSort, CanTab, CanTotal, Direction, FilterValue, Rows, Table, TableAsk,
    TableData, TableFooter,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    Get,
    Post,
}

#[derive(Clone, Debug, navis::TableRow)]
pub struct Trace {
    #[table_row(key)]
    pub id: String,
    pub method: Method,
    pub uri: String,
    pub status: i32,
    pub took_ms: f64,
    pub failed: bool,
    pub started_at: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kept {
    Errors,
}

pub struct Traces;

#[navis::table_data]
impl TableData for Traces {
    type Row = Trace;
    type Narrow = Kept;

    fn table(table: Table<Traces>) -> Table<Traces> {
        table
            .column(Trace::method)
            .badge()
            .column(Trace::uri)
            .searchable()
            .column(Trace::status)
            .sortable()
            .column(Trace::took_ms)
            .numeric(1)
            .sortable()
            .footer_sum()
            .footer_range()
            .column(Trace::started_at)
            .since()
            .default_sort(Trace::started_at, Direction::Descending)
            .filter(Trace::method)
            .filter(Trace::status)
            .filter(Trace::failed)
            .tab("Errors", Kept::Errors)
            .group_rows_by(Trace::method)
            .row_link(|trace: &Trace| Some(format!("/traces/{}", trace.id)))
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        let _search: Option<&str> = ask.search();
        let _sort: Option<(&str, Direction)> = ask.sort();
        let _methods: Option<FilterValue<Method>> = ask.filter(Trace::method);
        if let Some(FilterValue::Between { from, to }) = ask.filter(Trace::status) {
            let _ends: (Option<i32>, Option<i32>) = (from, to);
        }
        let _failed = matches!(ask.filter(Trace::failed), Some(FilterValue::Is(true)));
        let _errors = ask.tab() == Some(&Kept::Errors);
        let _grouped: Option<&str> = ask.group();
        let footers: Vec<(&str, TableFooter, Value<'static>)> = ask
            .footers()
            .iter()
            .map(|(column, footer)| (*column, *footer, Value::Double(Some(0.0))))
            .collect();
        let _ = (ask.request(), ask.offset(), ask.limit(), ask.counts());
        Ok(Rows::counted(Vec::new(), 0).with_footers(footers))
    }

    async fn count(&self, ask: TableAsk<'_, Self>) -> navis::Result<Option<u64>> {
        let _ = (ask.search(), ask.tab(), ask.filter(Trace::status));
        Ok(Some(0))
    }
}

impl CanSearch for Traces {}
impl CanSort for Traces {}
impl CanFilter for Traces {}
impl CanTab for Traces {}
impl CanTotal for Traces {}
impl CanGroup for Traces {}

fn main() {}

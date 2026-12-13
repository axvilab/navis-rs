// A plugin's filter kind for one type, on a filter of another; a column's kind on a filter.
#![allow(dead_code, unused_imports)]
use laravel::model::{BelongsTo, BelongsToMany, model};
use navis::{Columns, Complete, Currency, Empty, LabelPosition, Place, RecordView, Table};
use laravel::db::{Condition, Expr};
use navis::kind::{CellContent, CellContext, CellValue, ColumnKind, FilterContext, FilterControl, FilterKind};
use navis::table::FilterCursor;
use navis::WholeNumber;

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub customer_id: i64,
    pub total_cents: i64,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
    #[belongs_to_many(table = "order_tags")]
    pub tags: BelongsToMany<Tag>,
}

#[laravel::input(fills = Order)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreOrder {
    pub number: String,
    pub customer_id: i64,
    pub total_cents: i64,
}

pub struct Exact;

impl FilterKind<i64> for Exact {
    type Chosen = i64;
    fn read(&self, text: &str) -> Option<i64> {
        text.parse().ok()
    }
    fn write(&self, chosen: &i64) -> String {
        chosen.to_string()
    }
    fn condition(&self, column: Expr, chosen: &i64, _: &FilterContext<'_>) -> Option<Condition> {
        Some(column.eq(*chosen))
    }
    fn control(&self, chosen: Option<&i64>, _: &FilterContext<'_>) -> FilterControl {
        FilterControl::text(chosen.map(i64::to_string).unwrap_or_default())
    }
    fn chip(&self, chosen: &i64, _: &FilterContext<'_>) -> String {
        chosen.to_string()
    }
}

pub struct Thousands;

impl ColumnKind<i64> for Thousands {
    fn show(&self, value: &CellValue, _cx: &CellContext<'_>) -> CellContent {
        CellContent::text(value.plain())
    }
}

fn table(table: Table<Order>) -> Table<Order, impl Complete> {
    table.filter(Order::number).kind(Exact)
}

fn column_kind(table: Table<Order>) -> Table<Order, impl Complete> {
    table.filter(Order::total_cents).kind(Thousands)
}

fn main() {}

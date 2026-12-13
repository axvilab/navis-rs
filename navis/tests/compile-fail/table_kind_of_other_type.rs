// A plugin's kind for one type, on a column of another.
#![allow(dead_code, unused_imports)]
use laravel::model::{BelongsTo, BelongsToMany, model};
use navis::{Columns, Complete, Currency, Empty, LabelPosition, Place, RecordView, Table};
use navis::kind::{CellContent, CellContext, CellValue, ColumnKind};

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

pub struct Thousands;

impl ColumnKind<i64> for Thousands {
    fn show(&self, value: &CellValue, _cx: &CellContext<'_>) -> CellContent {
        CellContent::text(value.plain())
    }
}

fn table(table: Table<Order>) -> Table<Order, impl Complete> {
    table.column(Order::number).kind(Thousands)
}

fn main() {}

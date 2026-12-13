// A plugin's filter option needs a filter of the type its kind filters.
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

pub struct Few;

impl<T: WholeNumber> FilterKind<T> for Few {
    type Chosen = bool;
    fn read(&self, text: &str) -> Option<bool> {
        (text == "few").then_some(true)
    }
    fn write(&self, _: &bool) -> String {
        "few".to_owned()
    }
    fn condition(&self, column: Expr, _: &bool, _: &FilterContext<'_>) -> Option<Condition> {
        Some(column.le(5))
    }
    fn control(&self, chosen: Option<&bool>, _: &FilterContext<'_>) -> FilterControl {
        FilterControl::yes_no(chosen.copied())
    }
    fn chip(&self, _: &bool, _: &FilterContext<'_>) -> String {
        "Few".to_owned()
    }
}

pub trait FewFilters<T> {
    fn few(self) -> Self
    where
        T: WholeNumber;
}

impl<M: laravel::model::Model, C: FilterCursor<Value = T>, T> FewFilters<T> for Table<M, C> {
    fn few(self) -> Self
    where
        T: WholeNumber,
    {
        self.kind(Few)
    }
}

fn table(table: Table<Order>) -> Table<Order, impl Complete> {
    table.filter(Order::number).few()
}

fn after_a_column(table: Table<Order>) -> Table<Order, impl Complete> {
    table.column(Order::total_cents).few()
}

fn main() {}

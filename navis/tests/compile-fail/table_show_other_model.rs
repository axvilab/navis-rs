// `.show(..)` names a column of the model the belongs-to leads to: another model's is
// refused, and so is a column after one that isn't a relation's.
#![allow(dead_code, unused_imports)]
use laravel::Enum;
use laravel::model::{BelongsTo, BelongsToMany, HasMany, model};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use navis::{Color, Currency, Direction, Table};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Placed,
    Paid,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Local,
    Abroad,
}

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub orders: HasMany<Order>,
    #[belongs_to_many(table = "wishlists")]
    pub wishlist: BelongsToMany<Product>,
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub customer_id: i64,
    pub status: Status,
    pub origin: Option<Origin>,
    pub total_cents: i64,
    pub shipped_on: Option<Date>,
    pub placed_at: Timestamp,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
}

fn other_model(table: Table<Order>) -> Table<Order, impl navis::Complete> {
    table.column(Order::customer).show(Product::name)
}

fn plain_column(table: Table<Order>) -> Table<Order, impl navis::Complete> {
    table.column(Order::number).show(Customer::name)
}

fn main() {}

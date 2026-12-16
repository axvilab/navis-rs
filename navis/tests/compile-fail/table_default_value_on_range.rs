// A filter of numbers or dates asks for a range, so it starts with one: `.default_range(..)`.
#![allow(dead_code, unused_imports)]
use std::time::Duration;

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

fn number(table: Table<Order>) -> Table<Order, impl navis::Complete> {
    table.filter(Order::total_cents).default_value(10_000)
}

fn date(table: Table<Order>) -> Table<Order, impl navis::Complete> {
    table.filter(Order::shipped_on).default_value(Date::default())
}

fn main() {}

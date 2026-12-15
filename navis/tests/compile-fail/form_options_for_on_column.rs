// The records offered for another field's value are a relation's: the key column names none.
#![allow(dead_code, unused_imports)]
use laravel::Enum;
use laravel::db::Builder;
use laravel::model::{BelongsTo, BelongsToMany, model};
use laravel::time::civil::Date;
use navis::{Complete, Form};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
pub enum Speed {
    Slow,
    Fast,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
pub enum Carrier {
    Ship,
    Plane,
}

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
    pub shipped_on: Option<Date>,
    pub speed: Option<Speed>,
    pub carrier: Carrier,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
    #[belongs_to_many(table = "order_tags")]
    pub tags: BelongsToMany<Tag>,
}

fn form(form: Form<Order>) -> Form<Order, impl Complete> {
    form.field(Order::customer)
        .field(Order::total_cents)
        .options_for(Order::customer, |tags: Builder<Tag>, customer: i64| tags.filter(Tag::id.eq(customer)))
}

fn main() {}

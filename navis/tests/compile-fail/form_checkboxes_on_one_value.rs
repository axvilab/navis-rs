// Boxes are ticked in a list; one value is picked with radio buttons.
#![allow(dead_code, unused_imports)]
use laravel::db::{Builder, Json};
use laravel::http::UploadedFile;
use laravel::model::{BelongsTo, BelongsToMany, model};
use laravel::time::civil::Date;
use navis::block::Callout;
use navis::{Columns, Complete, Currency, FileKind, Form, Place};

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize, laravel::Enum)]
pub enum Finish {
    Brass,
    Bronze,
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
    pub photo: Option<String>,
    pub finish: Finish,
    pub finishes: Json<Vec<Finish>>,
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
    #[fill(skip)]
    pub photo: Option<UploadedFile>,
}

fn form(form: Form<Order>) -> Form<Order, impl Complete> {
    form.field(Order::finish).checkboxes()
}

fn main() {}

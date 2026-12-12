// A field's action reads the fields of its own model's form.
#![allow(dead_code)]
use laravel::model::model;
use navis::{Action, Done, Values};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
}

fn main() {
    let _ = Action::<Product>::new("Suggest").run_form(async |_: Option<Product>, form: Values<Product>| {
        let _ = form.get(Order::number);
        Ok(Done::notice("Suggested"))
    });
}

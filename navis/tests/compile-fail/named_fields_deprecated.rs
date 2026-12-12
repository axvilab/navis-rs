// A field named by its text is deprecated: `#[derive(navis::Fields)]` names it with its type.
#![deny(deprecated)]
#![allow(dead_code)]
use laravel::model::model;
use navis::{Action, Done, RecordContext, Values};

#[model]
pub struct User {
    pub id: i64,
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Restock {
    pub note: Option<String>,
}

fn main() {
    let _ = Action::<Product>::new("Restock")
        .run(async |_cx: RecordContext<User, Product>, _restock: Restock| Ok(Done::notice("Restocked")))
        .form(|form| form.field_named("note"));
    let _ = Action::<Product>::new("Suggest").run_form(async |_: Option<Product>, form: Values<Product>| {
        let _ = form.text_named("note");
        Ok(Done::notice("Suggested"))
    });
}

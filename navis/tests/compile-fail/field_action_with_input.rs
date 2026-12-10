// A field's action runs on the form as it is; it asks nothing of its own.
use laravel::model::model;
use navis::{Action, Done, Values};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Prefix {
    pub prefix: String,
}

fn main() {
    let _ = Action::<Product>::new("Generate")
        .run_form(async |_: Option<Product>, _: Values<Product>, _: Prefix| Ok(Done::set(Product::name, "x")));
}

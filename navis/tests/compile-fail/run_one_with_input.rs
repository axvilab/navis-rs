// After `.input::<T>()`, an action runs with the record and what it asked.
use laravel::model::model;
use navis::{Action, Done};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Restock {
    pub quantity: i64,
}

fn main() {
    let _ = Action::<Product>::new("Restock")
        .input::<Restock>()
        .run(async |_product: Product| Ok(Done::notice("Restocked")));
}

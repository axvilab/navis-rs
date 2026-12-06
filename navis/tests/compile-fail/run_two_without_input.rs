// An action that asks nothing runs with the record alone.
use laravel::model::model;
use navis::{Action, Done};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

fn main() {
    let _ = Action::<Product>::new("Restock").run(async |_product: Product, _quantity: i64| Ok(Done::notice("Restocked")));
}

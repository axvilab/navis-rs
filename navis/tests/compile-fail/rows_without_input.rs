// A form writes the records of a relation in `rows(..)`: without an input there is none.
use laravel::model::{HasMany, model};
use navis::Resource;

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
    #[has_many]
    pub lines: HasMany<Line>,
}

#[model]
pub struct Line {
    pub id: i64,
    pub order_id: i64,
    pub quantity: i32,
}

pub struct Orders;

#[navis::resource(rows(lines))]
impl Resource for Orders {
    type Model = Order;
}

fn main() {}

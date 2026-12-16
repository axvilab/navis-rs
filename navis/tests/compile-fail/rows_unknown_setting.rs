// What `rows(..)` takes of a relation.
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

#[laravel::input(fills = Line)]
pub struct StoreLine {
    #[fill(skip)]
    pub id: Option<i64>,
    pub quantity: i32,
}

#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct StoreOrder {
    pub number: String,
    #[fill(skip)]
    pub lines: Vec<StoreLine>,
}

pub struct Orders;

#[navis::resource(input = StoreOrder, rows(lines(order = Line::quantity)))]
impl Resource for Orders {
    type Model = Order;
}

fn main() {}

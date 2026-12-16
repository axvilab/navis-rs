// Only a has-many has rows: a has-one is one record.
use laravel::model::{HasOne, model};
use navis::Resource;

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
    #[has_one]
    pub lines: HasOne<Line>,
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

#[navis::resource(input = StoreOrder, rows(lines))]
impl Resource for Orders {
    type Model = Order;
}

fn main() {}

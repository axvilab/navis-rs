// A list of orders shows columns of the orders' table.
use laravel::model::model;
use navis::Resource;
use navis::block::RecordList;

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;
}

fn main() {
    let _ = RecordList::<Orders>::new().columns((Order::number, Product::name));
}

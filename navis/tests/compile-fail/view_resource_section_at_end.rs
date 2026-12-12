// Under `#[navis::resource]` a resource's `fn view` returns `RecordView<Order>` as it always did;
// a section with no detail after it is still an error, at the return type the attribute completes.
use laravel::model::model;
use navis::{RecordView, Resource};

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
}

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;

    fn view(view: RecordView<Order>) -> RecordView<Order> {
        view.detail(Order::number).section("More")
    }
}

fn main() {}

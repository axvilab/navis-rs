// A button runs an action on a record of the action's own resource.
use laravel::model::model;
use navis::block::Button;
use navis::{ActionName, Resource};

#[model]
pub struct Order {
    pub id: i64,
}

#[model]
pub struct Product {
    pub id: i64,
}

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;
}

const UNARCHIVE: ActionName<Orders> = ActionName::new("unarchive");

fn undo(product: &Product) -> Button {
    Button::action(UNARCHIVE, product)
}

fn main() {
    let _ = undo;
}

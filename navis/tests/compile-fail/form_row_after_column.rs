// `.row(..)` follows the has-many whose rows it describes.
use laravel::model::{HasMany, model};
use navis::{Form, Resource, RowForm};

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

#[navis::resource(input = StoreOrder, rows(lines))]
impl Resource for Orders {
    type Model = Order;

    fn form(form: Form<Order>) -> Form<Order> {
        form.field(Order::lines)
            .field(Order::number)
            .row(|line: RowForm<Line, StoreLine>| line.field(Line::quantity))
    }
}

fn main() {}

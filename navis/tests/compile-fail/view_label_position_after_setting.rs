// `.label_position(..)` after a page's setting would land on the detail before it.
#![allow(dead_code, unused_imports)]
use laravel::model::{BelongsTo, BelongsToMany, model};
use navis::{Columns, Complete, Empty, LabelPosition, Place, RecordView};

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub customer_id: i64,
    pub total_cents: i64,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
    #[belongs_to_many(table = "order_tags")]
    pub tags: BelongsToMany<Tag>,
}

#[laravel::input(fills = Order)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreOrder {
    pub number: String,
    pub customer_id: i64,
    pub total_cents: i64,
}

fn view(view: RecordView<Order>) -> RecordView<Order, impl Complete> {
    view.detail(Order::number).open_in(Place::Modal).label_position(LabelPosition::Inline)
}

fn main() {}

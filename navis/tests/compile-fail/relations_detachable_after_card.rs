// A card shows the one record of a relation, and takes none from it.
#![allow(dead_code, unused_imports)]
use laravel::model::{BelongsTo, model};
use navis::{Complete, Relations};

#[model]
pub struct Order {
    pub id: i64,
    pub customer_id: i64,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
}

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
}

fn relations(relations: Relations<Order>) -> Relations<Order, impl Complete> {
    relations.card(Order::customer).detachable()
}

fn main() {}

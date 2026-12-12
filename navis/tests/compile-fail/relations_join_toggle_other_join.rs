// `.join_toggle(..)` switches a column of the relation's own join row, not another's.
#![allow(dead_code, unused_imports)]
use laravel::model::{BelongsTo, BelongsToMany, HasMany, join_row, joined, model};
use navis::{Complete, RelatedLayout, Relations};

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub orders: HasMany<Order>,
    #[belongs_to_many]
    pub groups: BelongsToMany<Group, Membership>,
    #[belongs_to_many(table = "wishlists")]
    pub wishlist: BelongsToMany<Order>,
}

#[model]
pub struct Order {
    pub id: i64,
    pub customer_id: i64,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
}

#[model]
pub struct Group {
    pub id: i64,
    pub name: String,
}

#[join_row]
pub struct Membership {
    #[default]
    pub admin: bool,
}

#[join_row]
pub struct Badge {
    #[default]
    pub shown: bool,
}

fn relations(relations: Relations<Customer>) -> Relations<Customer, impl Complete> {
    relations
        .list(Customer::groups)
        .join_toggle(Badge::shown, |shown| joined!(Badge { shown }))
}

fn main() {}

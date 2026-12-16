// A many-to-many's list attaches and detaches without being asked to.
#![allow(dead_code, unused_imports)]
use laravel::model::{BelongsToMany, model};
use navis::{Complete, Relations};

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    #[belongs_to_many]
    pub groups: BelongsToMany<Group>,
}

#[model]
pub struct Group {
    pub id: i64,
    pub name: String,
}

fn relations(relations: Relations<Customer>) -> Relations<Customer, impl Complete> {
    relations.list(Customer::groups).attachable()
}

fn main() {}

// Every option of a record's cards and related lists follows its item: a list's after a list,
// a many-to-many's after a many-to-many's list, `.join_toggle(..)` with the relation's own join
// row, `.without_edit()` after a list or a card, the layout anywhere, and a function of its own
// changes the lists in any state.
#![allow(dead_code)]
use laravel::model::{BelongsTo, BelongsToMany, HasMany, HasOne, join_row, joined, model};
use navis::relations::cursor::{OnCard, OnList, OnManyToManyList};
use navis::{Complete, Cursor, RelatedLayout, Relations, Resource};

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub orders: HasMany<Order>,
    #[has_one]
    pub address: HasOne<Option<Address>>,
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
pub struct Address {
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

pub struct Customers;

#[navis::resource(relations(orders, address, groups(join = Membership), wishlist))]
impl Resource for Customers {
    type Model = Customer;

    fn relations(relations: Relations<Customer>) -> Relations<Customer> {
        relations
            .layout(RelatedLayout::Stacked)
            .card(Customer::address)
            .without_edit()
            .read_only()
            .list(Customer::orders)
            .without_create()
            .without_edit()
            .without_delete()
            .attachable()
            .detachable()
            .list(Customer::groups)
            .without_attach()
            .without_detach()
            .join_toggle(Membership::admin, |admin| joined!(Membership { admin }))
            .without_create()
            .list(Customer::wishlist)
            .read_only()
            .layout(RelatedLayout::Tabs)
    }
}

/// A function of its own takes the lists in any state and ends on a finished item.
fn orders<C: Cursor>(relations: Relations<Customer, C>) -> Relations<Customer, impl Complete> {
    relations.list(Customer::orders).without_delete()
}

fn chained(relations: Relations<Customer>) -> Relations<Customer, impl Complete> {
    orders(relations.card(Customer::address))
}

/// The states, as the chain names them.
fn states(relations: Relations<Customer>) {
    let _: Relations<Customer, OnCard<Address>> = relations.card(Customer::address);
}

fn lists(relations: Relations<Customer>) {
    let list: Relations<Customer, OnList<Order>> = relations.list(Customer::orders);
    let _: Relations<Customer, OnManyToManyList<Group, Membership>> = list.list(Customer::groups);
}

fn main() {}

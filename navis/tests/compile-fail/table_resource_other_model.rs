// The attribute writes the state the table ends on into the return type the resource wrote, and
// an error about it points at what the resource wrote: here a table of another model.
use laravel::model::model;
use navis::{Resource, Table};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Order>) -> Table<Order> {
        table
    }
}

fn main() {}

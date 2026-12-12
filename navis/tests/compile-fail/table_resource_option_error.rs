// Under `#[navis::resource]` a resource's `fn table` returns `Table<Product>` as it always did;
// an option that doesn't fit its column is still an error at the option.
use laravel::model::model;
use navis::{Currency, Resource, Table};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table.column(Product::name).money_minor(Currency::USD)
    }
}

fn main() {}

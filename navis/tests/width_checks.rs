//! A column given no room stops the application at start. In a binary of its own: the resource
//! below breaks every app built here.

mod support;

use navis::{Resource, Table, Width};
use support::{Product, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table.column(Product::name).width(Width::Fr(0))
    }
}

#[tokio::test]
#[should_panic(expected = "Navis: the table of `Product` gives `name` the width Fr(0); use a share of 1 or more")]
async fn a_column_without_room_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

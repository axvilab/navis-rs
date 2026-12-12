//! The search looks in text, whole numbers and an enum's values, so a searchable column of
//! another kind stops the application at start. An enum carries no mark in its type, so the
//! table asks the column's type when it is built. In a binary of its own: the resource below
//! breaks every app built here.

mod support;

use navis::{Icon, Resource, Table};
use support::{Product, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
    const ICON: Icon = Icon::Package;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .searchable()
            .column(Product::released_on)
            .searchable()
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the table of `Product` searches `released_on`, a date; search text, whole numbers or an enum's values, and filter by the others: `.filter(..)`"
)]
async fn searching_a_date_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

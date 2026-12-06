//! The database doesn't hold a computed column, so sorting by one stops the application at start.
//! In a binary of its own: the resource below breaks every app built here.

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
            .computed("doubled", |product: &Product| product.price_cents * 2)
            .sortable()
    }
}

#[tokio::test]
#[should_panic(expected = "the computed column `doubled` of the table of `Product` can't be sorted by")]
async fn sorting_by_a_computed_column_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

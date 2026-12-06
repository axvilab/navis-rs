//! A group inside another group has no heading row to stand on, so the application doesn't start.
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
        table.group("Sale", |group| {
            group
                .column(Product::name)
                .group("Price", |inner| inner.column(Product::price_cents))
        })
    }
}

#[tokio::test]
#[should_panic(expected = "the table of `Product` puts a group inside the group `Sale`")]
async fn a_group_inside_a_group_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

//! A table that starts with a page size it doesn't offer stops the application at start. In a
//! binary of its own: the resource below breaks every app built here.

mod support;

use navis::{PageSize, Resource, Table};
use support::{Product, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .page_sizes([PageSize::Rows(5), PageSize::Rows(20)])
            .per_page(PageSize::Rows(7))
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the table of `Product` starts with pages of 7 rows, which isn't one of its page sizes"
)]
async fn a_first_page_size_not_offered_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

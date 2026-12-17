//! A tab whose condition asks for the time where the table is described stops the application at
//! start, before there is any, and the message says what to write instead. In a binary of its
//! own: the resource below breaks every app built here.

mod support;

use navis::{Resource, Table};
use support::{Product, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table.tab("Released", Product::released_on.le(laravel::now().date()))
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: `fn table` of `Products` runs once, at start, before there is a time, a user or a request. A \
                tab whose condition needs one takes it in `.tab_using(..)`"
)]
async fn a_tab_that_asks_for_the_time_at_start_says_what_to_write() {
    let _ = support::app(sqlite()).await;
}

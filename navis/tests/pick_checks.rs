//! Options narrow the records a belongs-to's field picks from, so a field that picks nothing
//! can't take them: the application stops at start. In a binary of its own: the resource below
//! breaks every app built here.

mod support;

use laravel::db::Builder;
use navis::{Form, Resource};
use support::{Product, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    pub name: String,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name).options(|products: Builder<Product>| products)
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the form of `Product` gives `name` options, which only the key of a belongs-to in `relations(..)` or a many-to-many in `sync(..)` takes"
)]
async fn options_on_a_field_that_picks_nothing_stop_the_application() {
    let _ = support::app(sqlite()).await;
}

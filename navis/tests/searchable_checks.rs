//! Only an enum's values are searched in a list, so a form that asks it of another field doesn't
//! start. In a binary of its own: the resource below breaks every app built here.

mod support;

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
        form.field(Product::name).searchable()
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the form of `Product` searches the values of `name`, which isn't one of an enum's values"
)]
async fn a_searchable_text_field_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

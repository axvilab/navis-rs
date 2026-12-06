//! A field can't span more columns than its section has, so such a form stops the application at
//! start. In a binary of its own: the resource below breaks every app built here.

mod support;

use navis::{Columns, Form, Resource};
use support::{Product, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    pub name: String,
    pub sku: String,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.section("Main").field(Product::name).span(Columns::Three)
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the field `name` of `Products`'s form spans 3 columns, but its section “Main” has 2; give it fewer, or give the section more with `.columns(..)`"
)]
async fn a_field_wider_than_its_section_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

//! A field a form doesn't send must be one its input struct can do without; one it can't stops
//! the application, which would otherwise fail every save from that form. In a binary of its
//! own: the resource below breaks every app built here.

mod support;

use navis::{Form, Resource};
use support::{Product, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct ProductInput {
    #[validate(required)]
    pub name: String,
    #[validate(required)]
    pub sku: String,
}

pub struct Products;

#[navis::resource(input = ProductInput)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::sku).disabled_on_edit()
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the field `sku` isn't sent by the edit form (disabled_on_edit), so `ProductInput::sku` must be an `Option`/`Sometimes`"
)]
async fn a_required_field_a_form_doesnt_send_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

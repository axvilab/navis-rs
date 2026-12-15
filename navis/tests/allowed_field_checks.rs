//! A field some users don't get must be one the form for a new record can do without; one it
//! can't stops the application, which would otherwise fail every record they create. In a binary
//! of its own: the resource below breaks every app built here.

mod support;

use navis::{Form, PageContext, Resource};
use support::{Product, User, sqlite};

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
        form.field(Product::sku)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the form of `Products` keeps the field `sku` from some users (`.allowed(..)`), and a new record is saved without it then, so `ProductInput::sku` must be an `Option`/`Sometimes`"
)]
async fn a_field_a_new_record_needs_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

//! A window whose text names a placeholder nothing fills stops the application at start. In a
//! binary of its own: the resource below breaks every app built here.

mod support;

use navis::{Form, Resource, Window};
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
        form.window(Window::new().heading("Product :titel"))
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the window of `Products`'s form says “Product :titel”, but `:titel` names nothing; it may name :title, :label, :plural"
)]
async fn a_placeholder_nothing_fills_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

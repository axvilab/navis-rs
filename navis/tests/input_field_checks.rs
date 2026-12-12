//! A field named through an input struct must be one of the structs the form saves through: a
//! resource may save through two, so the form's type can't say which, and a field of another
//! struct stops the application at start. In a binary of its own: the resource below breaks
//! every app built here.

mod support;

use navis::{Form, Resource};
use support::{Product, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    pub name: String,
}

/// Another struct, with a field of the same name.
#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Rename {
    pub name: String,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Rename::name).label("Name")
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the form of `Product` names `Rename::name`, but it saves through `StoreProduct`; name a field of that struct"
)]
async fn a_field_of_another_input_struct_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

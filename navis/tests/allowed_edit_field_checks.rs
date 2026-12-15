//! A field some users don't get and the form for a record needs is given the record's value; one
//! that is no column of the model has none, and stops the application. In a binary of its own: the
//! resource below breaks every app built here.

mod support;

use navis::{Form, PageContext, RecordContext, Resource};
use support::{Product, User, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct UpdateProduct {
    #[validate(required)]
    pub name: String,
    /// The record's own value stands in for it.
    #[validate(required)]
    pub sku: String,
    #[fill(skip)]
    pub announce: bool,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::sku)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .field(UpdateProduct::announce)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
    }

    async fn update(
        _cx: RecordContext<User, Product>,
        _input: &UpdateProduct,
        update: laravel::model::UpdateBuilder<'_, Product>,
    ) -> navis::Result<()> {
        update.await
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the form of `Products` keeps the field `announce` from some users (`.allowed(..)`), and the record has no value to keep for it, so `UpdateProduct::announce` must be an `Option`/`Sometimes`"
)]
async fn a_field_a_record_has_no_value_for_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

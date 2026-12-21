//! A text field shown as a password with `.kind(PasswordKind)`, such as a token or a webhook's
//! address kept as a secret: never filled in, kept when left empty, and typed by the test helper.

mod support;

use laravel::testing::prelude::*;
use laravel::validation::Sometimes;
use navis::kind::PasswordKind;
use navis::testing::PanelTesting;
use navis::{Form, Resource};
use support::{Product, app_with, products, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct ProductInput {
    #[validate(required)]
    pub name: String,
    pub notes: Sometimes<Option<String>>,
}

pub struct Products;

#[navis::resource(input = ProductInput)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name).field(Product::notes).kind(PasswordKind)
    }
}

async fn notes_of(app: &laravel::Application) -> Option<String> {
    app.scope(async || Product::find(1).await)
        .await
        .unwrap()
        .and_then(|product| product.notes)
}

#[tokio::test]
async fn a_secret_left_empty_keeps_the_one_saved() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    products(&app, 1).await.unwrap();
    let panel = app.panel_as(&admin);
    let product = app.scope(async || Product::find(1).await).await.unwrap().unwrap();

    panel
        .edit::<Products>(&product)
        .fill(ProductInput::notes, "tok-1234")
        .await
        .assert_saved();
    assert_eq!(notes_of(&app).await.as_deref(), Some("tok-1234"));

    // The form never shows it, and sent with its box empty it keeps it.
    let form = app.get("/admin/products/1/edit").acting_as(&admin).await;
    form.assert_ok()
        .assert_see("type=\"password\"")
        .assert_dont_see("tok-1234");
    panel
        .edit::<Products>(&product)
        .fill(ProductInput::name, "Renamed")
        .await
        .assert_saved();
    assert_eq!(notes_of(&app).await.as_deref(), Some("tok-1234"));
}

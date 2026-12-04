//! Fields beyond one plain box: money, and the others a form offers.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::create;
use laravel::testing::prelude::*;
use navis::{Form, Resource};
use serde_json::json;
use support::{Product, app, on_each_database};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    pub sku: String,
    #[validate(min_value(0))]
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::price_cents).label("Price").money_minor("USD")
    }
}

fn fields(price: &str) -> [(&str, &str); 5] {
    [
        ("name", "Rope"),
        ("sku", "SKU-1"),
        ("price_cents", price),
        ("status", "active"),
        ("in_stock", "0"),
    ]
}

async fn money_is_typed_in_whole_units_and_kept_in_cents(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<span class=\"nv-affix is-prefix\"><span>$</span></span>")
        .assert_see("name=\"price_cents\" id=\"nv-field-price_cents\" type=\"text\"")
        .assert_see("inputmode=\"decimal\"");

    // Written as people write it, with a group space and a decimal comma.
    app.post("/admin/products")
        .acting_as(&admin)
        .form(fields("1 234,50"))
        .await
        .assert_redirect_to("/admin/products");
    app.assert_database_has("products", json!({ "sku": "SKU-1", "price_cents": 123_450 }))
        .await;

    // Edited in dollars again.
    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .await
        .assert_see("value=\"1234.50\"");
    Ok(())
}

async fn an_amount_that_cant_be_kept_is_refused(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        create!(Product {
            name: "Rope",
            sku: "SKU-1",
            price_cents: 100,
            status: "active"
        })
        .await
    })
    .await?;
    for typed in ["19.999", "ten", "-1"] {
        app.post("/admin/products/1")
            .acting_as(&admin)
            .from("/admin/products/1/edit")
            .form(fields(typed))
            .await
            .assert_redirect_back_with_errors(&["price_cents"]);
    }
    // What was typed comes back as typed.
    app.post("/admin/products/1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .form(fields("19.999"))
        .await
        .assert_status(422)
        .assert_see("value=\"19.999\"");
    // A good amount comes back as typed too when another field is wrong.
    let mut wrong = fields("19,99");
    wrong[0] = ("name", "");
    app.post("/admin/products/1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .form(wrong)
        .await
        .assert_status(422)
        .assert_see("value=\"19,99\"");
    // And on the form's own page, which gets it back through the session.
    app.post("/admin/products/1")
        .acting_as(&admin)
        .from("/admin/products/1/edit")
        .form(wrong)
        .follow_redirects()
        .await
        .assert_ok()
        .assert_see("id=\"nv-field-name-error\"")
        .assert_see("value=\"19,99\"");
    app.assert_database_has("products", json!({ "id": 1, "price_cents": 100 }))
        .await;
    Ok(())
}

on_each_database! {
    money_is_typed_in_whole_units_and_kept_in_cents => "navis_fields_1",
    an_amount_that_cant_be_kept_is_refused => "navis_fields_2",
}

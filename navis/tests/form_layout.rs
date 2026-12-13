mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use navis::{Form, Resource};
use serde_json::json;
use support::{Product, app, on_each_database};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required, max_length(40))]
    pub name: String,
    pub sku: String,
    #[validate(min_value(0))]
    pub price_cents: i64,
    #[validate(one_of("active", "draft"))]
    pub status: String,
    pub in_stock: bool,
}

/// A product created in two steps.
pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.step("Basics")
            .field(Product::name)
            .field(Product::sku)
            .field(Product::price_cents)
            .step("Stock")
            .field(Product::status)
            .field(Product::in_stock)
    }
}

/// Sent by the script, as a step's "Next" sends it from a page.
fn from_script(request: TestRequest) -> TestRequest {
    request.header("hx-request", "true").header("hx-target", "nv-page-form")
}

/// "Next" checks the fields of the steps up to its own, saves nothing, and says nothing of the
/// steps after it.
async fn next_checks_only_the_steps_so_far(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    from_script(app.post("/admin/products").acting_as(&admin))
        .form([
            ("_check", "0"),
            ("name", ""),
            ("price_cents", "-1"),
            ("status", "sold"),
            ("in_stock", "0"),
        ])
        .await
        .assert_unprocessable()
        .assert_see("The Name field is required.")
        .assert_see("The Price cents field must be at least 0.")
        .assert_dont_see("The selected Status is invalid.");

    from_script(app.post("/admin/products").acting_as(&admin))
        .form([
            ("_check", "0"),
            ("name", "Rope"),
            ("sku", "R-1"),
            ("price_cents", "5"),
            ("status", "sold"),
            ("in_stock", "0"),
        ])
        .await
        .assert_no_content();

    from_script(app.post("/admin/products").acting_as(&admin))
        .form([
            ("_check", "1"),
            ("name", "Rope"),
            ("sku", "R-1"),
            ("price_cents", "5"),
            ("status", "sold"),
            ("in_stock", "0"),
        ])
        .await
        .assert_unprocessable()
        .assert_see("The selected Status is invalid.");

    from_script(app.post("/admin/products").acting_as(&admin))
        .form([
            ("_check", "1"),
            ("name", "Rope"),
            ("sku", "R-1"),
            ("price_cents", "5"),
            ("status", "active"),
            ("in_stock", "0"),
        ])
        .await
        .assert_no_content();
    app.assert_database_missing("products", json!({ "name": "Rope" })).await;

    // The whole form saves as any other.
    app.post("/admin/products")
        .acting_as(&admin)
        .form([
            ("name", "Rope"),
            ("sku", "R-1"),
            ("price_cents", "5"),
            ("status", "active"),
            ("in_stock", "0"),
        ])
        .await
        .assert_redirect_to("/admin/products");
    app.assert_database_has("products", json!({ "name": "Rope" })).await;
    Ok(())
}

on_each_database! {
    next_checks_only_the_steps_so_far => "navis_layout_1",
}

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::civil::Date;
use navis::{Form, Resource};
use serde_json::json;
use support::{Order, OrderPolicy, Product, User, app, on_each_database, products};

/// What the product form may write. `sku` isn't here, so a form can never change it.
#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required, max_length(40))]
    pub name: String,
    #[validate(min_value(0))]
    pub price_cents: i64,
    #[validate(one_of("active", "draft"))]
    pub status: String,
    pub in_stock: bool,
    pub released_on: Option<Date>,
    #[validate(max_length(500))]
    pub notes: Option<String>,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
            .placeholder("Braided dock line")
            .field(Product::price_cents)
            .label("Price")
            .helper("In cents.")
            .section("Availability")
            .section_description("Stock and dates.")
            .field(Product::in_stock)
            .section("Notes")
            .field(Product::notes)
            .textarea()
            .wide()
    }
}

/// The model fills `sku` itself, as an application would in a hook.
impl Product {
    async fn with_sku(name: &str) -> laravel::Result<Self> {
        create!(Product {
            name,
            sku: "SKU-900",
            price_cents: 500,
            status: "active",
            in_stock: true
        })
        .await
    }
}

#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct StoreOrder {
    #[validate(required)]
    pub reference: String,
    pub is_paid: bool,
}

pub struct Orders;

#[navis::resource(input = StoreOrder, policy = OrderPolicy)]
impl Resource for Orders {
    type Model = Order;
}

/// No input struct: the users can be seen and deleted, not created or edited.
pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

async fn the_form_has_a_field_for_each_field_of_the_input(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/orders")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/orders/create\"")
        .assert_see("New order");

    app.get("/admin/orders/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<title>Create order · Harbor Supplies</title>")
        .assert_see("action=\"/admin/orders\"")
        .assert_see_in_order(&[
            "name=\"reference\"",
            "name=\"is_paid\" value=\"0\"",
            "type=\"checkbox\"",
        ])
        .assert_see("Create");

    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "placeholder=\"Braided dock line\"",
            "Price",
            "In cents.",
            "Status",
            "Availability",
            "Stock and dates.",
            "In stock",
            "Released on",
            "Notes",
            "data-span=\"full\"",
            "<textarea",
        ])
        .assert_dont_see("Price cents")
        .assert_see("type=\"number\"")
        .assert_dont_see("name=\"sku\"");
    Ok(())
}

async fn a_valid_form_creates_a_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let created = app
        .post("/admin/orders")
        .acting_as(&admin)
        .form([("reference", "ORD-77"), ("is_paid", "0"), ("is_paid", "1")])
        .await;
    created.assert_redirect_to("/admin/orders");
    app.assert_database_has("orders", json!({ "reference": "ORD-77", "is_paid": true }))
        .await;
    app.get("/admin/orders")
        .acting_as(&admin)
        .with_cookies_from(&created)
        .await
        .assert_see("Created")
        .assert_see("ORD-77");

    // An unticked box sends only the "0" before it.
    app.post("/admin/orders")
        .acting_as(&admin)
        .form([("reference", "ORD-78"), ("is_paid", "0")])
        .await;
    app.assert_database_has("orders", json!({ "reference": "ORD-78", "is_paid": false }))
        .await;
    Ok(())
}

async fn an_invalid_form_comes_back_with_what_was_typed(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || Product::with_sku("Rope").await).await?;
    let refused = app
        .post("/admin/products/1")
        .acting_as(&admin)
        .from("/admin/products/1/edit")
        .form([
            ("name", ""),
            ("price_cents", "-5"),
            ("status", "sold"),
            ("in_stock", "0"),
        ])
        .await;
    refused.assert_redirect_back_with_errors(&["name", "price_cents", "status"]);
    app.assert_database_has("products", json!({ "id": 1, "name": "Rope", "price_cents": 500 }))
        .await;

    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .with_cookies_from(&refused)
        .await
        .assert_ok()
        .assert_see("fields need your attention")
        .assert_see("value=\"-5\"")
        .assert_see("nv-field-error");
    Ok(())
}

async fn the_edit_form_shows_the_record_and_saves_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_see("href=\"/admin/products/1/edit\"")
        .assert_see("href=\"/admin/products/2/edit\"");

    app.get("/admin/products/2/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<title>Edit product · Harbor Supplies</title>")
        .assert_see("action=\"/admin/products/2\"")
        .assert_see("value=\"Product 02\"")
        .assert_see("value=\"2099\"")
        .assert_see("type=\"date\"")
        .assert_see("value=\"2026-01-05\"")
        .assert_see("Save changes");

    // `sku` and `id` aren't in the input struct: sending them changes nothing.
    let saved = app
        .post("/admin/products/2")
        .acting_as(&admin)
        .form([
            ("name", "  Hawser  "),
            ("price_cents", "4500"),
            ("status", "draft"),
            ("in_stock", "0"),
            ("released_on", ""),
            ("sku", "HACKED"),
            ("id", "99"),
        ])
        .await;
    saved.assert_redirect_to("/admin/products");
    app.assert_database_has(
        "products",
        json!({ "id": 2, "name": "Hawser", "price_cents": 4500, "status": "draft", "in_stock": false, "sku": "SKU-002", "released_on": null }),
    )
    .await;
    app.assert_database_has("products", json!({ "id": 1, "name": "Product 01" }))
        .await;
    app.get("/admin/products")
        .acting_as(&admin)
        .with_cookies_from(&saved)
        .await
        .assert_see("Saved");

    app.get("/admin/products/999/edit")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.get("/admin/products/abc/edit")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.post("/admin/products/999")
        .acting_as(&admin)
        .form([("name", "x")])
        .await
        .assert_not_found();
    Ok(())
}

async fn a_resource_without_an_input_has_no_form(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/users")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("/admin/users/create")
        .assert_dont_see("/edit\"");
    app.get("/admin/users/create")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.get("/admin/users/1/edit")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.post("/admin/users")
        .acting_as(&admin)
        .form([("name", "x")])
        .await
        .assert_not_found();
    app.post("/admin/users/1")
        .acting_as(&admin)
        .form([("name", "x")])
        .await
        .assert_not_found();
    app.assert_database_has("users", json!({ "id": 1, "name": "Demo Admin" }))
        .await;
    Ok(())
}

async fn the_policy_decides_who_creates_and_edits(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            create!(Order { reference: "ORD-1" }).await?;
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await
        })
        .await?;

    app.get("/admin/orders")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_see("ORD-1")
        .assert_dont_see("/admin/orders/create")
        .assert_dont_see("/admin/orders/1/edit");
    app.get("/admin/orders/create")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    app.get("/admin/orders/1/edit")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    app.post("/admin/orders")
        .acting_as(&clerk)
        .form([("reference", "ORD-2"), ("is_paid", "0")])
        .await
        .assert_forbidden();
    app.post("/admin/orders/1")
        .acting_as(&clerk)
        .form([("reference", "CHANGED"), ("is_paid", "1")])
        .await
        .assert_forbidden();
    app.assert_database_count("orders", 1).await;
    app.assert_database_has("orders", json!({ "id": 1, "reference": "ORD-1", "is_paid": false }))
        .await;
    Ok(())
}

on_each_database! {
    the_form_has_a_field_for_each_field_of_the_input => "navis_forms_1",
    a_valid_form_creates_a_record => "navis_forms_2",
    an_invalid_form_comes_back_with_what_was_typed => "navis_forms_3",
    the_edit_form_shows_the_record_and_saves_it => "navis_forms_4",
    a_resource_without_an_input_has_no_form => "navis_forms_5",
    the_policy_decides_who_creates_and_edits => "navis_forms_6",
}

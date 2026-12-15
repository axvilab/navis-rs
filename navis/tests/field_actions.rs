mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{Action, Color, Currency, Done, Filled, Form, Icon, Resource, Values};
use support::{Order, OrderPolicy, Product, app, on_each_database, products};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    #[validate(required)]
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::sku)
            .suffix_action(Action::new("Generate").icon(Icon::WandSparkles).run_form(
                async |product: Option<Product>, form: Values<Product>| {
                    // From the name as typed, and the record's id when there is one.
                    let name = form.text(Product::name).unwrap_or_default();
                    let letters: String = name.chars().filter(char::is_ascii_alphabetic).take(3).collect();
                    let number = product.map_or(0, |product| product.id);
                    Ok(
                        Filled::set(Product::sku, format!("{}-{number:03}", letters.to_uppercase()))
                            .and_set(Product::status, "draft"),
                    )
                },
            ))
            .field(Product::name)
            .prefix_action(Action::new("Tidy").confirm("Tidy the name of :title?").run_form(
                async |_: Option<Product>, form: Values<Product>| {
                    let name = form.text(Product::name).unwrap_or_default();
                    let mut letters = name.chars();
                    let tidy: String = letters
                        .next()
                        .map(|first| first.to_uppercase().chain(letters).collect())
                        .unwrap_or_default();
                    Ok(Filled::set(Product::name, tidy))
                },
            ))
            .suffix_action(
                Action::new("Clear")
                    .color(Color::Danger)
                    .confirm("Clear the name of this :label?")
                    .run_form(async |_: Option<Product>, _: Values<Product>| Ok(Filled::set(Product::name, ""))),
            )
            .field(Product::price_cents)
            .money_minor(Currency::USD)
            .suffix_action(
                Action::new("Check the price")
                    .run_form(async |_: Option<Product>, _: Values<Product>| Ok(Done::notice("The price looks right"))),
            )
            .prefix_action(
                Action::new("Round").run_form(async |_: Option<Product>, _: Values<Product>| {
                    Ok(Filled::set(Product::price_cents, 1999))
                }),
            )
    }
}

/// The same products, their price kept in whole dollars.
pub struct WholePrices;

#[navis::resource(input = StoreProduct)]
impl Resource for WholePrices {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
            .field(Product::price_cents)
            .money(Currency::USD)
            .suffix_action(
                Action::new("Round")
                    .run_form(async |_: Option<Product>, _: Values<Product>| Ok(Filled::set(Product::price_cents, 20))),
            )
    }
}

#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct StoreOrder {
    #[validate(required)]
    pub reference: String,
}

pub struct Orders;

#[navis::resource(input = StoreOrder, policy = OrderPolicy)]
impl Resource for Orders {
    type Model = Order;

    fn form(form: Form<Order>) -> Form<Order> {
        form.field(Order::reference).suffix_action(
            Action::new("Next reference")
                .run_form(async |_: Option<Order>, _: Values<Order>| Ok(Filled::set(Order::reference, "ORD-9"))),
        )
    }
}

/// Who may renumber an order or suggest its reference: asked about an order, and, for suggesting,
/// in the form for a new one too, where only the first admin may.
pub struct ReferencePolicy;

#[laravel::auth::policy]
impl ReferencePolicy {
    pub fn renumber(user: &support::User, _order: &Order) -> bool {
        user.is_admin
    }
    pub fn suggest(user: &support::User, _order: &Order) -> bool {
        user.is_admin
    }
    pub fn suggest_new(user: &support::User) -> bool {
        user.email == "demo@example.com"
    }
}

/// Orders again, their reference's actions guarded by a policy of their own.
pub struct Shipments;

#[navis::resource(input = StoreOrder, policy = OrderPolicy)]
impl Resource for Shipments {
    type Model = Order;
    const SLUG: Option<&'static str> = Some("shipments");

    fn form(form: Form<Order>) -> Form<Order> {
        form.field(Order::reference)
            .suffix_action(
                Action::new("Renumber")
                    .policy(ReferencePolicy::renumber)
                    .run_form(async |_: Option<Order>, _: Values<Order>| Ok(Filled::set(Order::reference, "ORD-R"))),
            )
            .prefix_action(
                Action::new("Suggest")
                    .policy(ReferencePolicy::suggest)
                    .policy_for_new(ReferencePolicy::suggest_new)
                    .run_form(async |_: Option<Order>, _: Values<Order>| Ok(Filled::set(Order::reference, "ORD-S"))),
            )
    }
}

/// Without the script a field's action answers with a redirect to the form's page, which shows
/// what the form holds now: that page, followed.
async fn back_at(app: &Application, admin: &support::User, sent: &TestResponse, form: &str) -> TestResponse {
    sent.assert_redirect_to(form);
    app.get(form).acting_as(admin).with_cookies_from(sent).await
}

async fn a_fields_action_is_a_button_in_its_box(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "id=\"nv-field-sku\"",
            "<button type=\"submit\" class=\"nv-affix-button\" aria-label=\"Generate\" data-tooltip=\"Generate\" formaction=\"/admin/products/fields/sku/generate\" formnovalidate=\"\" hx-post=\"/admin/products/fields/sku/generate\" hx-target=\"#nv-page-form\" hx-select=\"#nv-page-form\" hx-swap=\"morph:outerHTML\"",
        ])
        // A button at the box's start, before the box.
        .assert_see_in_order(&[
            "aria-label=\"Tidy\"",
            "formaction=\"/admin/products/fields/name/tidy\"",
            "data-confirm=\"Tidy the name of the new product?\"",
            "id=\"nv-field-name\"",
        ]);
    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("formaction=\"/admin/products/1/fields/sku/generate\"")
        .assert_see("data-confirm=\"Tidy the name of Product 01?\"");
    Ok(())
}

async fn a_fields_action_fills_the_form_without_saving(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    // Without the script: a redirect to the form's page, so a reload doesn't send the action
    // again; the page shows the action's values and keeps what was typed.
    let sent = app
        .post("/admin/products/fields/sku/generate")
        .acting_as(&admin)
        .form([
            ("name", "Brass hook"),
            ("sku", ""),
            ("price_cents", "1234"),
            ("status", "active"),
            ("back", "/admin/products?sort=name"),
        ])
        .await;
    // Still leading back to the table it was opened from.
    back_at(
        &app,
        &admin,
        &sent,
        "/admin/products/create?back=%2Fadmin%2Fproducts%3Fsort%3Dname",
    )
    .await
    .assert_ok()
    .assert_see("<title>Product: new record · Harbor Supplies</title>")
    .assert_see("value=\"BRA-000\"")
    .assert_see("value=\"Brass hook\"")
    .assert_see("value=\"1234\"")
    .assert_see("value=\"draft\"")
    .assert_see("value=\"/admin/products?sort=name\"");
    app.assert_database_count("products", 1).await;
    // What the session kept shows once; the page after shows the record again.
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("value=\"BRA-000\"");
    // A record's form comes back at its own page.
    let sent = app
        .post("/admin/products/1/fields/sku/generate")
        .acting_as(&admin)
        .form([("name", "Rope"), ("sku", "SKU-001")])
        .await;
    back_at(&app, &admin, &sent, "/admin/products/1/edit")
        .await
        .assert_ok()
        .assert_see("value=\"ROP-001\"")
        .assert_see("value=\"Rope\"");
    app.assert_database_has("products", serde_json::json!({ "id": 1, "sku": "SKU-001" }))
        .await;
    // With the script: the same form, which it puts in place of the one sent.
    app.post("/admin/products/1/fields/sku/generate")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-page-form")
        .form([("name", "Rope"), ("sku", "SKU-001")])
        .await
        .assert_ok()
        .assert_see("id=\"nv-page-form\"")
        .assert_see("value=\"ROP-001\"");
    app.assert_database_has("products", serde_json::json!({ "id": 1, "sku": "SKU-001" }))
        .await;
    // A notice shows with the form: in the page, or for the script in a header.
    let sent = app
        .post("/admin/products/fields/price_cents/check-the-price")
        .acting_as(&admin)
        .form([("name", "Rope")])
        .await;
    back_at(&app, &admin, &sent, "/admin/products/create")
        .await
        .assert_ok()
        .assert_see("The price looks right")
        .assert_see("value=\"Rope\"");
    app.post("/admin/products/fields/price_cents/check-the-price")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-page-form")
        .form([("name", "Rope")])
        .await
        .assert_header_contains("hx-trigger", "The price looks right");
    // No such action, field or record.
    for path in [
        "/admin/products/fields/sku/fly",
        "/admin/products/fields/status/generate",
        "/admin/products/99/fields/sku/generate",
    ] {
        app.post(path)
            .acting_as(&admin)
            .form([("name", "Rope")])
            .await
            .assert_not_found();
    }
    Ok(())
}

async fn a_fields_action_sets_money_as_the_box_shows_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    // Cents, shown in whole units, with the language's decimal separator.
    let sent = app
        .post("/admin/products/1/fields/price_cents/round")
        .acting_as(&admin)
        .form([("name", "Rope"), ("price_cents", "5")])
        .await;
    back_at(&app, &admin, &sent, "/admin/products/1/edit")
        .await
        .assert_ok()
        .assert_see("value=\"19.99\"")
        .assert_dont_see("value=\"1999\"");
    app.post("/admin/products/1/fields/price_cents/round")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("accept-language", "uk")
        .form([("name", "Rope"), ("price_cents", "5")])
        .await
        .assert_ok()
        .assert_see("value=\"19,99\"");
    // Saved as it is shown, the amount is the cents the action set.
    app.post("/admin/products/1")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .form([
            ("name", "Rope"),
            ("sku", "SKU-001"),
            ("price_cents", "19,99"),
            ("status", "active"),
        ])
        .await;
    app.assert_database_has("products", serde_json::json!({ "id": 1, "price_cents": 1999 }))
        .await;
    // Whole units, as the field keeps them, written the same way: the currency's decimals and
    // the language's separator, in the form and from an action alike.
    app.post("/admin/whole-prices/1/fields/price_cents/round")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form([("name", "Rope"), ("price_cents", "5")])
        .await
        .assert_ok()
        .assert_see("value=\"20.00\"");
    app.post("/admin/whole-prices/1/fields/price_cents/round")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("accept-language", "uk")
        .form([("name", "Rope"), ("price_cents", "5")])
        .await
        .assert_ok()
        .assert_see("value=\"20,00\"");
    app.get("/admin/whole-prices/1/edit")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("value=\"1999,00\"");
    Ok(())
}

async fn a_fields_question_is_asked_in_the_form_without_the_script(
    connection: ConnectionConfig,
) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    let sent = app
        .post("/admin/products/1/fields/name/tidy")
        .acting_as(&admin)
        .form([("name", "rope"), ("sku", "SKU-001")])
        .await;
    back_at(&app, &admin, &sent, "/admin/products/1/edit")
        .await
        .assert_ok()
        .assert_see("Tidy the name of Product 01?")
        .assert_see(
            "formaction=\"/admin/products/1/fields/name/tidy\" formnovalidate=\"\" name=\"_confirmed\" value=\"1\"",
        )
        .assert_see("value=\"rope\"");
    // The form for a new record has no title yet: the question names the new record.
    let sent = app
        .post("/admin/products/fields/name/tidy")
        .acting_as(&admin)
        .form([("name", "rope")])
        .await;
    back_at(&app, &admin, &sent, "/admin/products/create")
        .await
        .assert_ok()
        .assert_see("Tidy the name of the new product?");
    app.get("/admin/products/create")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("data-confirm=\"Tidy the name of новий запис?\"");
    let sent = app
        .post("/admin/products/1/fields/name/tidy")
        .acting_as(&admin)
        .form([("name", "rope"), ("sku", "SKU-001"), ("_confirmed", "1")])
        .await;
    back_at(&app, &admin, &sent, "/admin/products/1/edit")
        .await
        .assert_ok()
        .assert_see("value=\"Rope\"")
        .assert_dont_see("name=\"_confirmed\" value=\"1\"");
    Ok(())
}

async fn a_fields_action_is_allowed_as_its_form_is(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            create!(Order { reference: "ORD-1" }).await?;
            create!(support::User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await
        })
        .await?;
    // The clerk may neither create orders nor change them, so the action is refused.
    for path in [
        "/admin/orders/fields/reference/next-reference",
        "/admin/orders/1/fields/reference/next-reference",
    ] {
        app.post(path)
            .acting_as(&clerk)
            .form([("reference", "x")])
            .await
            .assert_forbidden();
    }
    app.post("/admin/orders/1/fields/reference/next-reference")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form([("reference", "x")])
        .await
        .assert_ok()
        .assert_see("value=\"ORD-9\"");
    Ok(())
}

async fn a_fields_own_policy_holds_in_the_form_for_a_new_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let second = app
        .scope(async || {
            create!(Order { reference: "ORD-1" }).await?;
            create!(support::User {
                name: "Second Admin",
                email: "second@example.com",
                is_admin: true,
                password: "demo-password"
            })
            .await
        })
        .await?;
    // About a record, both are the admin's.
    app.get("/admin/shipments/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("formaction=\"/admin/shipments/1/fields/reference/renumber\"")
        .assert_see("formaction=\"/admin/shipments/1/fields/reference/suggest\"");
    // In the form for a new record, an action whose policy is about a record isn't offered or
    // run; the one that says who may run it there is the first admin's only.
    app.get("/admin/shipments/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("fields/reference/renumber")
        .assert_see("formaction=\"/admin/shipments/fields/reference/suggest\"");
    app.get("/admin/shipments/create")
        .acting_as(&second)
        .await
        .assert_ok()
        .assert_dont_see("fields/reference/renumber")
        .assert_dont_see("fields/reference/suggest");
    for (user, path) in [
        (&admin, "/admin/shipments/fields/reference/renumber"),
        (&second, "/admin/shipments/fields/reference/renumber"),
        (&second, "/admin/shipments/fields/reference/suggest"),
    ] {
        app.post(path)
            .acting_as(user)
            .header("HX-Request", "true")
            .form([("reference", "x")])
            .await
            .assert_forbidden();
    }
    app.post("/admin/shipments/fields/reference/suggest")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form([("reference", "x")])
        .await
        .assert_ok()
        .assert_see("value=\"ORD-S\"");
    Ok(())
}

async fn a_fields_action_keeps_its_colour_and_names_the_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    // The button and its question are in the action's colour, the question naming the record
    // with `:label` as a row's does.
    for page in ["/admin/products/create", "/admin/products/1/edit"] {
        app.get(page).acting_as(&admin).await.assert_ok().assert_see_in_order(&[
            "id=\"nv-field-name\"",
            "aria-label=\"Clear\" data-color=\"danger\"",
            "data-confirm=\"Clear the name of this product?\"",
            "data-confirm-color=\"danger\"",
        ]);
    }
    // Without the script the question is asked in the form, its answer in the action's colour.
    let sent = app
        .post("/admin/products/1/fields/name/clear")
        .acting_as(&admin)
        .form([("name", "rope"), ("sku", "SKU-001")])
        .await;
    back_at(&app, &admin, &sent, "/admin/products/1/edit")
        .await
        .assert_ok()
        .assert_see("Clear the name of this product?")
        .assert_see_in_order(&[
            "data-color=\"danger\" data-size=\"sm\"",
            "formaction=\"/admin/products/1/fields/name/clear\" formnovalidate=\"\" name=\"_confirmed\" value=\"1\"",
        ]);
    Ok(())
}

/// Enter in a field presses the form's first button of type submit: the form's own, not the one
/// of a field's action that stands before "Create".
async fn enter_sends_the_form_not_a_fields_action(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let html = app
        .get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .text()
        .to_owned();
    let form = html.split("id=\"nv-page-form\"").nth(1).unwrap_or_default();
    let first = form.split("<button type=\"submit\"").nth(1).unwrap_or_default();
    let first = first.split('>').next().unwrap_or_default();
    assert!(
        first.contains("nv-visually-hidden") && !first.contains("formaction"),
        "{first}"
    );
    assert!(form.contains("formaction=\"/admin/products/fields/"));
    Ok(())
}

on_each_database! {
    enter_sends_the_form_not_a_fields_action => "navis_field_actions_enter",
    a_fields_action_keeps_its_colour_and_names_the_record => "navis_field_actions_7",
    a_fields_own_policy_holds_in_the_form_for_a_new_record => "navis_field_actions_6",
    a_fields_action_is_a_button_in_its_box => "navis_field_actions_1",
    a_fields_action_fills_the_form_without_saving => "navis_field_actions_2",
    a_fields_question_is_asked_in_the_form_without_the_script => "navis_field_actions_3",
    a_fields_action_is_allowed_as_its_form_is => "navis_field_actions_4",
    a_fields_action_sets_money_as_the_box_shows_it => "navis_field_actions_5",
}

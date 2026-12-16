//! Forms whose fields are checked as they are filled in: which forms say so to the script, and
//! what a check of a record's form answers.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::prelude::*;
use navis::{Action, Actions, Done, Form, InputForm, Page, PageContext, RecordContext, Resource};
use serde_json::json;
use support::{Product, User, app, app_with, on_each_database, products, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required, max_length(40))]
    pub name: String,
    #[validate(required, unique(Product::sku, ignore = route("key")))]
    pub sku: String,
    #[validate(min_value(0))]
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Restock {
    #[validate(min_value(1))]
    pub amount: i64,
}

async fn restock(_cx: RecordContext<User, Product>, _input: Restock) -> navis::Result<Done> {
    Ok(Done::notice("Restocked"))
}

fn actions(actions: Actions<Product>) -> Actions<Product> {
    actions
        .row(Action::new("restock").run(restock))
        .row(Action::new("refill").run(restock).form(|form| form.precognitive(true)))
}

/// Says nothing of it.
pub struct Plain;

#[navis::resource(input = StoreProduct)]
impl Resource for Plain {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("plain");

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        self::actions(actions)
    }
}

pub struct Checked;

#[navis::resource(input = StoreProduct)]
impl Resource for Checked {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("checked");

    fn form(form: Form<Product>) -> Form<Product> {
        form.precognitive(true)
    }
}

pub struct Unchecked;

#[navis::resource(input = StoreProduct)]
impl Resource for Unchecked {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("unchecked");

    fn form(form: Form<Product>) -> Form<Product> {
        form.precognitive(false)
    }
}

async fn order_more(_cx: PageContext<User>, _input: Restock) -> navis::Result<Done> {
    Ok(Done::notice("Ordered"))
}

#[navis::page(slug = "plain-page")]
async fn plain_page(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Order").add(InputForm::new().run(order_more)))
}

#[navis::page(slug = "checked-page")]
async fn checked_page(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Order").add(InputForm::new().run(order_more).precognitive(true)))
}

#[navis::page(slug = "unchecked-page")]
async fn unchecked_page(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Order").add(InputForm::new().run(order_more).precognitive(false)))
}

/// Off unless the form or the panel says, and the form has the last word.
#[tokio::test]
async fn the_nearest_setting_wins() -> laravel::Result<()> {
    let always = [
        "/admin/checked/create",
        "/admin/checked/1/edit",
        "/admin/plain/actions/refill?records[]=1",
        "/admin/checked-page",
    ];
    let never = [
        "/admin/unchecked/create",
        "/admin/unchecked/1/edit",
        "/admin/unchecked-page",
    ];
    let as_the_panel = [
        "/admin/plain/create",
        "/admin/plain/1/edit",
        "/admin/plain/actions/restock?records[]=1",
        "/admin/plain-page",
    ];
    for on in [false, true] {
        let (app, admin, _) =
            app_with(sqlite(), move |panel| if on { panel.precognitive(true) } else { panel }).await?;
        products(&app, 1).await?;
        let pages = always.iter().map(|page| (page, true));
        let pages = pages.chain(never.iter().map(|page| (page, false)));
        for (page, checked) in pages.chain(as_the_panel.iter().map(|page| (page, on))) {
            let shown = app.get(*page).acting_as(&admin).await;
            shown.assert_ok();
            let says = shown.text().contains(" data-precognitive");
            assert_eq!(says, checked, "{page} with the panel's {on}");
        }
    }
    Ok(())
}

/// A check of a record's form runs the rules of the fields it asks about as a save of that record
/// does, and saves nothing.
async fn a_records_field_is_checked(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, customer) = app(connection).await?;
    products(&app, 2).await?;
    let check = |sku: &'static str, only: &'static str| {
        app.post("/admin/checked/1")
            .acting_as(&admin)
            .header("hx-request", "true")
            .header("precognition", "true")
            .header("precognition-validate-only", only)
            .form([("name", ""), ("sku", sku), ("price_cents", "")])
    };
    // Its own is no clash, another's is.
    check("SKU-001", "sku")
        .await
        .assert_no_content()
        .assert_header("precognition-success", "true");
    check("SKU-002", "sku")
        .await
        .assert_unprocessable()
        .assert_json_path("errors", json!({ "sku": ["The Sku has already been taken."] }));
    check("SKU-009", "sku,name")
        .await
        .assert_unprocessable()
        .assert_json_path("errors", json!({ "name": ["The Name field is required."] }));
    app.assert_database_has("products", json!({ "id": 1, "sku": "SKU-001" }))
        .await;

    app.post("/admin/checked/99")
        .acting_as(&admin)
        .header("precognition", "true")
        .form([("sku", "SKU-009")])
        .await
        .assert_not_found();
    app.post("/admin/checked/1")
        .acting_as(&customer)
        .header("precognition", "true")
        .form([("sku", "SKU-009")])
        .await
        .assert_forbidden();
    Ok(())
}

on_each_database! {
    a_records_field_is_checked => "navis_precognitive_1",
}

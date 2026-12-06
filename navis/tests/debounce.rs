mod support;

use std::time::Duration;

use laravel::model;
use laravel::testing::prelude::*;
use navis::{Panel, Resource, Table, Trigger};
use support::{AuditEntry, Order, Product, User, app, products, sqlite};

/// A table that keeps the panel's pause, with a filter of its own.
pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .filter(Product::name)
            .debounce(Duration::ZERO)
            .filter(Product::price_cents)
            .filter(Product::in_stock)
    }
}

/// A table whose search waits longer than the panel's.
pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;

    fn table(table: Table<Order>) -> Table<Order> {
        table.search_debounce(Duration::from_millis(800))
    }
}

/// A table that searches when the box loses the focus.
pub struct AuditEntries;

#[navis::resource]
impl Resource for AuditEntries {
    type Model = AuditEntry;

    fn table(table: Table<AuditEntry>) -> Table<AuditEntry> {
        table.search_on(Trigger::Blur)
    }
}

/// A table that searches only on Enter, and with no pause at all would search on every key.
pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;

    fn table(table: Table<User>) -> Table<User> {
        table.search_on(Trigger::Enter).search_debounce(Duration::ZERO)
    }
}

/// What the search form of a table is triggered by.
fn search_trigger(html: &str) -> &str {
    html.split("id=\"nv-search-form\"")
        .nth(1)
        .and_then(|rest| rest.split("hx-trigger=\"").nth(1))
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_default()
}

/// What the form of the filter `name` is triggered by, in the filter menu.
fn filter_trigger<'a>(html: &'a str, name: &str) -> &'a str {
    html.split(&format!("id=\"nv-filter-form-{name}\""))
        .nth(1)
        .and_then(|rest| rest.split("hx-trigger=\"").nth(1))
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_default()
}

/// Built in, the search and a filter's boxes wait 500 ms; a filter of values to tick applies at
/// once. A filter's own pause wins, and `ZERO` sends on every key.
#[tokio::test]
async fn the_built_in_pause_and_a_filters_own() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    let page = app.get("/admin/products").acting_as(&admin).await;
    page.assert_ok();
    let html = page.text();
    assert_eq!(
        search_trigger(&html),
        "submit, input changed delay:500ms from:#nv-search"
    );
    assert_eq!(
        filter_trigger(&html, "price_cents"),
        "input changed delay:500ms, change delay:1ms, submit"
    );
    assert_eq!(filter_trigger(&html, "name"), "input changed, change delay:1ms, submit");
    assert_eq!(filter_trigger(&html, "in_stock"), "change, submit");
    Ok(())
}

/// A table's own pause and trigger win over the panel's. Enter always searches: it sends the
/// search form. Every trigger is the form's, so Enter takes the place of a search still waiting
/// for a pause (htmx keeps one waiting send per element), and a newer search replaces one on its
/// way; the committed value waits a tick, so Enter's `change` and `submit` send once.
#[tokio::test]
async fn a_tables_search_sets_its_own() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    // A generated table searches once a row has said which columns hold text.
    app.scope(async || {
        model::create!(Order { reference: "ORD-1" }).await?;
        model::create!(AuditEntry { what: "Signed in" }).await
    })
    .await?;
    for (path, trigger) in [
        ("/admin/orders", "submit, input changed delay:800ms from:#nv-search"),
        ("/admin/audit-entries", "submit, change delay:1ms from:#nv-search"),
        // Only Enter, which sends the search form: the box doesn't send itself.
        ("/admin/users", "submit"),
    ] {
        let page = app.get(path).acting_as(&admin).await;
        page.assert_ok()
            .assert_see("id=\"nv-search\"")
            .assert_see("hx-sync=\"this:replace\"");
        assert_eq!(search_trigger(&page.text()), trigger, "{path}");
    }
    Ok(())
}

/// The panel's pause is every table's that doesn't set its own, and every filter's.
#[tokio::test]
async fn the_panels_pause_is_the_default() -> laravel::Result<()> {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_views(support::views)
        .with_config(|config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", sqlite());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(Panel::<User>::new().debounce(Duration::from_millis(400)));
        })
        .create();
    let admin = app
        .scope(async || {
            laravel::db::transaction(async |tx| support::tables(tx).await).await?;
            model::create!(Order { reference: "ORD-1" }).await?;
            model::create!(User {
                name: "A",
                email: "a@example.com",
                is_admin: true,
                password: "x"
            })
            .await
        })
        .await?;
    products(&app, 1).await?;
    let page = app.get("/admin/products").acting_as(&admin).await;
    page.assert_ok();
    let html = page.text();
    assert_eq!(
        search_trigger(&html),
        "submit, input changed delay:400ms from:#nv-search"
    );
    assert_eq!(
        filter_trigger(&html, "price_cents"),
        "input changed delay:400ms, change delay:1ms, submit"
    );
    assert_eq!(filter_trigger(&html, "name"), "input changed, change delay:1ms, submit");
    let orders = app.get("/admin/orders").acting_as(&admin).await;
    assert_eq!(
        search_trigger(&orders.text()),
        "submit, input changed delay:800ms from:#nv-search"
    );
    Ok(())
}

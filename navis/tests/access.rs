mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::create;
use laravel::testing::prelude::*;
use navis::Resource;
use support::{AuditEntry, AuditEntryPolicy, Order, OrderPolicy, Product, User, app, on_each_database, products};

/// No policy: everyone who may enter the panel may do everything.
pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
}

pub struct Orders;

#[navis::resource(policy = OrderPolicy)]
impl Resource for Orders {
    type Model = Order;
}

pub struct AuditEntries;

#[navis::resource(policy = AuditEntryPolicy)]
impl Resource for AuditEntries {
    type Model = AuditEntry;
}

/// An admin, a clerk, and three orders of which the second is paid.
async fn shop(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            for (reference, is_paid) in [("ORD-1", false), ("ORD-2", true), ("ORD-3", false)] {
                create!(Order { reference, is_paid }).await?;
            }
            create!(AuditEntry { what: "signed in" }).await?;
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await
        })
        .await?;
    Ok((app, admin, clerk))
}

async fn a_resource_without_a_policy_is_open_to_the_panel(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 3).await?;
    let table = app.get("/admin/products").acting_as(&admin).await;
    table
        .assert_ok()
        .assert_see("formaction=\"/admin/products/bulk/delete\"")
        .assert_see("formaction=\"/admin/products/actions/delete\"")
        .assert_see("data-select-all");

    app.post("/admin/products/actions/delete")
        .acting_as(&admin)
        .form([
            ("records[]", "2"),
            ("back", "/admin/products?sort=name"),
            ("_confirmed", "1"),
        ])
        .await
        .assert_redirect_to("/admin/products?sort=name");
    app.assert_database_count("products", 2).await;
    app.assert_database_missing("products", serde_json::json!({ "id": 2 }))
        .await;
    Ok(())
}

async fn the_policy_decides_who_sees_a_resource(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;

    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_see("href=\"/admin/orders\"")
        .assert_see("href=\"/admin/audit-entries\"");
    app.get("/admin")
        .acting_as(&clerk)
        .await
        .assert_see("href=\"/admin/orders\"")
        .assert_dont_see("href=\"/admin/audit-entries\"");

    app.get("/admin/audit-entries")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("signed in");
    app.get("/admin/audit-entries")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    app.post("/admin/audit-entries/bulk/delete")
        .acting_as(&clerk)
        .form([("records[]", "1")])
        .await
        .assert_forbidden();
    app.assert_database_count("audit_entries", 1).await;
    Ok(())
}

async fn the_policy_decides_which_rows_may_be_deleted(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;

    // The clerk sees the orders and nothing to delete them with.
    let seen = app.get("/admin/orders").acting_as(&clerk).await;
    seen.assert_ok()
        .assert_see("ORD-2")
        .assert_dont_see("/admin/orders/actions/delete")
        .assert_dont_see("/admin/orders/bulk/delete")
        .assert_dont_see("data-select-all");

    // The admin may delete the unpaid ones: the paid order has no box and no button.
    let managed = app.get("/admin/orders").acting_as(&admin).await;
    managed
        .assert_ok()
        .assert_see("formaction=\"/admin/orders/actions/delete\" name=\"records[]\" value=\"1\"")
        .assert_see("formaction=\"/admin/orders/actions/delete\" name=\"records[]\" value=\"3\"")
        .assert_dont_see("formaction=\"/admin/orders/actions/delete\" name=\"records[]\" value=\"2\"")
        .assert_dont_see("name=\"records[]\" value=\"2\"");

    // A request made by hand gets no further than the policy: a row's delete is refused, and
    // the selected rows it may not delete are left out.
    app.post("/admin/orders/actions/delete")
        .acting_as(&clerk)
        .form([("records[]", "1"), ("_confirmed", "1")])
        .await
        .assert_forbidden();
    app.post("/admin/orders/bulk/delete")
        .acting_as(&clerk)
        .form([("records[]", "1"), ("_confirmed", "1")])
        .await
        .assert_redirect();
    app.assert_database_count("orders", 3).await;

    let deleted = app
        .post("/admin/orders/bulk/delete")
        .acting_as(&admin)
        .form([
            ("_confirmed", "1"),
            ("records[]", "1"),
            ("records[]", "2"),
            ("records[]", "nonsense"),
            ("records[]", "999"),
        ])
        .await;
    deleted.assert_redirect_to("/admin/orders");
    app.assert_database_missing("orders", serde_json::json!({ "id": 1 }))
        .await;
    app.assert_database_has("orders", serde_json::json!({ "id": 2 })).await;
    app.assert_database_count("orders", 2).await;

    // The next page says what happened, once.
    let after = app
        .get("/admin/orders")
        .acting_as(&admin)
        .with_cookies_from(&deleted)
        .await;
    after
        .assert_see("Deleted")
        .assert_see("One selected record was left out");
    Ok(())
}

async fn a_delete_only_comes_back_to_its_own_table(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    for back in [
        "https://evil.example/admin/orders",
        "//evil.example",
        "/admin/products",
        "/somewhere",
    ] {
        app.post("/admin/orders/bulk/delete")
            .acting_as(&admin)
            .form([("records[]", "999"), ("back", back), ("_confirmed", "1")])
            .await
            .assert_redirect_to("/admin/orders");
    }
    app.post("/admin/orders/bulk/delete")
        .form([("records[]", "1"), ("_confirmed", "1")])
        .await
        .assert_redirect_to("/admin/login");
    app.assert_database_count("orders", 3).await;
    Ok(())
}

/// With `require_policies`, the application doesn't start while a resource names no policy.
#[tokio::test]
#[should_panic(expected = "these resources name none: Products")]
async fn the_strict_panel_refuses_a_resource_without_a_policy() {
    use laravel::model;
    use navis::Panel;

    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_views(support::views)
        .with_config(|config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", support::sqlite());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(Panel::<User>::new().require_policies());
        })
        .create();
}

on_each_database! {
    a_resource_without_a_policy_is_open_to_the_panel => "navis_access_1",
    the_policy_decides_who_sees_a_resource => "navis_access_2",
    the_policy_decides_which_rows_may_be_deleted => "navis_access_3",
    a_delete_only_comes_back_to_its_own_table => "navis_access_4",
}

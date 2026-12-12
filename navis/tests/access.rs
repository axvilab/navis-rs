mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::create;
use laravel::testing::prelude::*;
use navis::{Form, Place, RecordView, Resource};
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

/// What the desk changes on an order.
#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct StoreOrder {
    pub reference: String,
}

/// Orders again, worked on over their table: created and shown in a window, edited in a drawer.
pub struct Desk;

#[navis::resource(input = StoreOrder, policy = OrderPolicy)]
impl Resource for Desk {
    type Model = Order;
    const SLUG: Option<&'static str> = Some("desk");

    fn form(form: Form<Order>) -> Form<Order> {
        form.create_in(Place::Modal).edit_in(Place::Drawer)
    }

    fn view(view: RecordView<Order>) -> RecordView<Order> {
        view.open_in(Place::Modal)
    }
}

/// A note on an order: an order with notes can't be deleted while they hold it.
#[laravel::model::model]
pub struct OrderNote {
    pub id: i64,
    pub order_id: i64,
    pub body: String,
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

/// The selected records go together or not at all: when the database refuses one, the others
/// stay too.
async fn a_bulk_delete_is_all_or_none(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("order_notes", |table| {
                    table.id();
                    table.foreign_id("order_id").constrained();
                    table.string("body");
                })
                .await
        })
        .await?;
        create!(OrderNote {
            order_id: 3,
            body: "Call first"
        })
        .await
    })
    .await?;

    app.post("/admin/orders/bulk/delete")
        .acting_as(&admin)
        .form([("_confirmed", "1"), ("records[]", "1"), ("records[]", "3")])
        .await;
    app.assert_database_count("orders", 3).await;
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

/// A request HTMX sends after the session ended gets `HX-Redirect` to the sign-in page, not the
/// sign-in page to put into the one on screen; after signing in the user is back on the page
/// they were on, whatever the request was for.
#[tokio::test]
async fn an_ended_session_sends_htmx_to_the_sign_in_page() -> laravel::Result<()> {
    let (app, admin, _) = shop(support::sqlite()).await?;

    let saved = app
        .post("/admin/orders/1")
        .header("hx-request", "true")
        .header("hx-current-url", "http://localhost/admin/orders/1/edit")
        .form([("reference", "ORD-1b")])
        .await;
    saved
        .assert_ok()
        .assert_header("HX-Redirect", "/admin/login")
        .assert_header_missing("location")
        .assert_dont_see("<html");
    assert_eq!(saved.text(), "");
    app.assert_database_has("orders", serde_json::json!({ "id": 1, "reference": "ORD-1" }))
        .await;
    app.post("/admin/login")
        .with_cookies_from(&saved)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin/orders/1/edit")
        .assert_authenticated_as(&admin);

    // A filter or a page of the table: back to the page on screen, not to the piece fetched.
    let searched = app
        .get("/admin/orders?search=ORD")
        .header("hx-request", "true")
        .header("hx-current-url", "http://localhost/admin/orders?sort=reference")
        .await;
    searched
        .assert_ok()
        .assert_header("HX-Redirect", "/admin/login")
        .assert_dont_see("<html");
    app.post("/admin/login")
        .with_cookies_from(&searched)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin/orders?sort=reference");

    // A link HTMX follows in place of the browser goes where it led.
    let followed = app
        .get("/admin/orders/2/edit")
        .header("hx-request", "true")
        .header("hx-boosted", "true")
        .header("hx-current-url", "http://localhost/admin/orders")
        .await;
    followed.assert_header("HX-Redirect", "/admin/login");
    app.post("/admin/login")
        .with_cookies_from(&followed)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin/orders/2/edit");
    Ok(())
}

/// A dialog or a drawer over the table names the page of its own that what it shows has, and
/// every request HTMX sends from inside it carries that page.
#[tokio::test]
async fn a_dialog_names_its_own_page_to_its_requests() -> laravel::Result<()> {
    let (app, admin, _) = shop(support::sqlite()).await?;
    let opened = |url: &'static str| {
        app.get(url)
            .acting_as(&admin)
            .header("hx-request", "true")
            .header("hx-target", "nv-overlay")
    };
    opened("/admin/desk/1/edit")
        .await
        .assert_ok()
        .assert_see("is-slide-over")
        .assert_see(r#"hx-headers='{"Navis-Page":"/admin/desk/1/edit"}'"#);
    opened("/admin/desk/create")
        .await
        .assert_ok()
        .assert_see(r#"hx-headers='{"Navis-Page":"/admin/desk/create"}'"#);
    opened("/admin/desk/1")
        .await
        .assert_ok()
        .assert_see(r#"id="nv-record-dialog""#)
        .assert_see(r#"hx-headers='{"Navis-Page":"/admin/desk/1"}'"#)
        // Its delete is a plain form, which sends no header: its address names the page.
        .assert_see(r#"delete?from=/admin/desk/1" id="nv-dialog-delete-record""#);
    app.get("/admin/desk/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(r#"delete" id="nv-delete-record""#)
        .assert_dont_see("?from=");
    // On a page of its own the form needs no such header.
    app.get("/admin/desk/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("Navis-Page");
    Ok(())
}

/// After the session ended, a request from a drawer or a dialog over the table leads, after
/// signing in, to the page of its own that what it showed has, not to the table behind it.
#[tokio::test]
async fn an_ended_session_comes_back_to_the_page_of_a_dialog() -> laravel::Result<()> {
    let (app, admin, _) = shop(support::sqlite()).await?;

    // Saving the form in the drawer.
    let saved = app
        .post("/admin/desk/1")
        .header("hx-request", "true")
        .header("hx-current-url", "http://localhost/admin/desk?sort=reference")
        .header("navis-page", "/admin/desk/1/edit")
        .form([("reference", "ORD-1b")])
        .await;
    saved
        .assert_ok()
        .assert_header("HX-Redirect", "/admin/login")
        .assert_dont_see("<html");
    app.assert_database_has("orders", serde_json::json!({ "id": 1, "reference": "ORD-1" }))
        .await;
    app.post("/admin/login")
        .with_cookies_from(&saved)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin/desk/1/edit")
        .assert_authenticated_as(&admin);

    // Deleting the record a window shows.
    let deleted = app
        .post("/admin/desk/actions/delete")
        .header("hx-request", "true")
        .header("hx-current-url", "http://localhost/admin/desk")
        .header("navis-page", "/admin/desk/1?back=%2Fadmin%2Fdesk")
        .form([("records[]", "1"), ("_confirmed", "1")])
        .await;
    deleted.assert_header("HX-Redirect", "/admin/login");
    app.post("/admin/login")
        .with_cookies_from(&deleted)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin/desk/1?back=%2Fadmin%2Fdesk");
    app.assert_database_count("orders", 3).await;
    Ok(())
}

/// A page named by the request that isn't the panel's is not followed: the user comes back to
/// the page the request was sent from.
#[tokio::test]
async fn an_ended_session_ignores_a_page_outside_the_panel() -> laravel::Result<()> {
    let (app, _, _) = shop(support::sqlite()).await?;
    for page in [
        "https://evil.example/",
        "//evil.example/admin/desk",
        "/other-app",
        "/administrator",
    ] {
        let saved = app
            .post("/admin/desk/1")
            .header("hx-request", "true")
            .header("hx-current-url", "http://localhost/admin/desk?page=2")
            .header("navis-page", page)
            .form([("reference", "ORD-1b")])
            .await;
        saved.assert_header("HX-Redirect", "/admin/login");
        app.post("/admin/login")
            .with_cookies_from(&saved)
            .form([("email", "demo@example.com"), ("password", "demo-password")])
            .await
            .assert_redirect_to("/admin/desk?page=2");
    }
    Ok(())
}

/// Without HTMX a guest still gets a plain redirect, and comes back to the page asked for.
#[tokio::test]
async fn an_ended_session_redirects_a_page_to_the_sign_in_page() -> laravel::Result<()> {
    let (app, _, _) = shop(support::sqlite()).await?;
    let page = app.get("/admin/orders/1/edit").await;
    page.assert_redirect_to("/admin/login")
        .assert_header_missing("HX-Redirect");
    app.post("/admin/login")
        .with_cookies_from(&page)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin/orders/1/edit");

    let saved = app.post("/admin/orders/1").form([("reference", "ORD-1b")]).await;
    saved
        .assert_redirect_to("/admin/login")
        .assert_header_missing("HX-Redirect");
    Ok(())
}

/// A form the browser sends itself after the session ended, such as a record's delete, comes
/// back after signing in to the page it was on, as the browser names it; a page of another site
/// or outside the panel is not followed.
#[tokio::test]
async fn an_ended_session_comes_back_to_the_page_a_form_was_on() -> laravel::Result<()> {
    let (app, admin, _) = shop(support::sqlite()).await?;
    let deleted = app
        .post("/admin/orders/actions/delete")
        .header("referer", "http://localhost/admin/orders/1?back=%2Fadmin%2Forders")
        .form([("records[]", "1"), ("_confirmed", "1")])
        .await;
    deleted
        .assert_redirect_to("/admin/login")
        .assert_header_missing("HX-Redirect");
    app.assert_database_count("orders", 3).await;
    app.post("/admin/login")
        .with_cookies_from(&deleted)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin/orders/1?back=%2Fadmin%2Forders")
        .assert_authenticated_as(&admin);

    // A plain form in a dialog over the table names the dialog's page in `from`: it wins
    // over the table the browser sends as the referer, and only while it is the panel's own.
    for (from, back) in [
        ("%2Fadmin%2Forders%2F2", "/admin/orders/2"),
        (
            "https%3A%2F%2Fevil.example%2Fadmin%2Forders%2F2",
            "/admin/orders?sort=reference",
        ),
        (
            "%2F%2Fevil.example%2Fadmin%2Forders%2F2",
            "/admin/orders?sort=reference",
        ),
    ] {
        let (app, _, _) = shop(support::sqlite()).await?;
        let deleted = app
            .post(format!("/admin/orders/actions/delete?from={from}"))
            .header("referer", "http://localhost/admin/orders?sort=reference")
            .form([("records[]", "2"), ("_confirmed", "1")])
            .await;
        deleted.assert_redirect_to("/admin/login");
        app.assert_database_count("orders", 3).await;
        app.post("/admin/login")
            .with_cookies_from(&deleted)
            .form([("email", "demo@example.com"), ("password", "demo-password")])
            .await
            .assert_redirect_to(back);
    }

    for referer in [
        Some("https://evil.example/admin/orders/1"),
        Some("http://localhost.evil.example/admin/orders/1"),
        Some("http://localhost:8080/admin/orders/1"),
        Some("https://localhost/admin/orders/1"),
        Some("//evil.example/admin/orders/1"),
        Some("/admin/orders/1"),
        Some("http://localhost/other-app"),
        Some("http://localhost/administrator"),
        None,
    ] {
        // An application each: signing in is limited to five attempts a minute.
        let (app, _, _) = shop(support::sqlite()).await?;
        let mut sent = app.post("/admin/orders/1");
        if let Some(referer) = referer {
            sent = sent.header("referer", referer);
        }
        let saved = sent.form([("reference", "ORD-1b")]).await;
        saved.assert_redirect_to("/admin/login");
        app.post("/admin/login")
            .with_cookies_from(&saved)
            .form([("email", "demo@example.com"), ("password", "demo-password")])
            .await
            .assert_redirect_to("/admin/");
    }
    Ok(())
}

/// The script's own requests (the column manager's choice, a picker's search, a markdown
/// preview) say they come from a script as HTMX does, and after the session ended get the same
/// `HX-Redirect`, not the sign-in page as their answer; signing in comes back to the page they
/// were sent from, or the page of the drawer they were sent from.
#[tokio::test]
async fn an_ended_session_sends_the_scripts_requests_to_the_sign_in_page() -> laravel::Result<()> {
    let (app, _, _) = shop(support::sqlite()).await?;
    let columns = app
        .post("/admin/columns/orders")
        .header("hx-request", "true")
        .header("hx-current-url", "http://localhost/admin/orders?sort=reference")
        .form([("choices", r#"{"hidden":["reference"]}"#)])
        .await;
    columns
        .assert_ok()
        .assert_header("HX-Redirect", "/admin/login")
        .assert_header_missing("location")
        .assert_cookie_missing("navis_columns_orders");
    assert_eq!(columns.text(), "");
    app.post("/admin/login")
        .with_cookies_from(&columns)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin/orders?sort=reference");

    let (app, _, _) = shop(support::sqlite()).await?;
    let picked = app
        .get("/admin/pick/desk/reference?search=ORD")
        .header("hx-request", "true")
        .header("hx-current-url", "http://localhost/admin/desk")
        .header("navis-page", "/admin/desk/1/edit")
        .await;
    picked.assert_ok().assert_header("HX-Redirect", "/admin/login");
    assert_eq!(picked.text(), "");
    app.post("/admin/login")
        .with_cookies_from(&picked)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin/desk/1/edit");

    let (app, _, _) = shop(support::sqlite()).await?;
    let preview = app
        .post("/admin/markdown")
        .header("hx-request", "true")
        .header("hx-current-url", "http://localhost/admin/orders/1/edit")
        .form([("text", "**bold**")])
        .await;
    preview.assert_ok().assert_header("HX-Redirect", "/admin/login");
    assert_eq!(preview.text(), "");
    app.post("/admin/login")
        .with_cookies_from(&preview)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin/orders/1/edit");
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
    a_bulk_delete_is_all_or_none => "navis_access_13",
}

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;
use navis::{
    Action, Actions, ButtonContent, Color, Done, Icon, Notice, Permission, RecordContext, Resource, RowActions, Shown,
    Table,
};
use support::{Order, Product, User, app, on_each_database, products};

/// What the reprice action asks: a new price, which starts at the product's own.
#[laravel::input]
#[validate(anyone)]
pub struct Reprice {
    #[validate(min_value(1))]
    pub price_cents: i64,
}

/// A job a bulk action dispatches instead of doing the work while the user waits.
#[derive(laravel::queue::Queueable)]
pub struct ArchiveProducts {
    pub ids: Vec<i64>,
}

#[queue::job]
impl ArchiveProducts {
    async fn handle(self) {}
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(Action::new("Reprice").icon(Icon::Tag).confirm("Reprice :title?").run(
                async |cx: RecordContext<User, Product>, reprice: Reprice| {
                    let mut product = cx.into_record();
                    product.update().price_cents(reprice.price_cents).await?;
                    Ok(Done::notice("Repriced"))
                },
            ))
            .row(
                Action::new("Mark draft")
                    .icon(Icon::FilePen)
                    .color(Color::Warning)
                    .confirm("Make :title a draft?")
                    .allowed(|cx: &RecordContext<User, Product>| cx.record().status == "active")
                    .run(async |cx: RecordContext<User, Product>| {
                        let mut product = cx.into_record();
                        product.update().status("draft".to_owned()).await?;
                        Ok(Done::notice(Notice::new("Now a draft").color(Color::Info)))
                    }),
            )
            .row(
                Action::new("Open the shop").run(async |cx: RecordContext<User, Product>| {
                    Ok(Done::redirect(format!("/shop/{}", cx.record().sku)).and_notice("Opened the shop"))
                }),
            )
            .bulk(
                Action::new("Mark in stock")
                    .icon(Icon::PackageCheck)
                    .run_many(async |products: Vec<Product>| {
                        for mut product in products {
                            product.update().in_stock(true).await?;
                        }
                        Ok(Done::notice("In stock"))
                    }),
            )
            .bulk(
                Action::new("Archive")
                    .confirm("Archive one product?|Archive :count products?")
                    .run_many(async |products: Vec<Product>| {
                        let ids = products.iter().map(|product| product.id).collect();
                        ArchiveProducts { ids }.dispatch().await?;
                        Ok(Done::notice("Archiving has started"))
                    }),
            )
            .bulk_limit(3)
    }
}

/// Orders are shipped only by admins and only once paid; nobody deletes them here.
pub struct OrderPolicy;

#[laravel::auth::policy]
impl OrderPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin || user.is_clerk
    }
    pub fn create(user: &User) -> bool {
        user.is_admin
    }
    pub fn view(user: &User, _order: &Order) -> bool {
        user.is_admin || user.is_clerk
    }
    pub fn update(user: &User, _order: &Order) -> bool {
        user.is_admin || user.is_clerk
    }
    pub fn delete(user: &User, _order: &Order) -> bool {
        user.is_admin
    }
    pub fn ship(user: &User, order: &Order) -> bool {
        user.is_admin && order.is_paid
    }
}

pub struct Orders;

#[navis::resource(policy = OrderPolicy)]
impl Resource for Orders {
    type Model = Order;

    fn actions(actions: Actions<Order>) -> Actions<Order> {
        actions
            .row(Action::new("Ship").icon(Icon::Truck).policy(OrderPolicy::ship).run(
                async |cx: RecordContext<User, Order>| {
                    let mut order = cx.into_record();
                    let shipped = format!("{}-SHIPPED", order.reference);
                    order.update().reference(shipped).await?;
                    Ok(Done::notice("Shipped"))
                },
            ))
            .row(
                Action::new("Cancel")
                    .permission(Permission::Delete)
                    .run(async |_: RecordContext<User, Order>| Ok(Done::notice("Cancelled"))),
            )
            .without_delete()
    }
}

/// The same orders, their actions placed by the table: the first beside edit with its label,
/// the rest in the menu, and one the action itself puts in the menu. Only a paid order is
/// reminded.
pub struct Ledger;

#[navis::resource]
impl Resource for Ledger {
    type Model = Order;

    fn table(table: Table<Order>) -> Table<Order> {
        table
            .column(Order::reference)
            .row_actions(RowActions::FirstInline(1))
            .row_action_content(ButtonContent::IconAndLabel)
    }

    fn actions(actions: Actions<Order>) -> Actions<Order> {
        actions
            .row(
                Action::new("Ship")
                    .icon(Icon::Truck)
                    .shown(Shown::Menu)
                    .run(async |_: RecordContext<User, Order>| Ok(Done::notice("Shipped"))),
            )
            .row(
                Action::new("Remind")
                    .allowed(|cx: &RecordContext<User, Order>| cx.record().is_paid)
                    .run(async |_: RecordContext<User, Order>| Ok(Done::notice("Reminded"))),
            )
            .row(
                Action::new("Refund")
                    .icon(Icon::Tag)
                    .run(async |_: RecordContext<User, Order>| Ok(Done::notice("Refunded"))),
            )
    }
}

/// What the desk's form changes of an order.
#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct StoreDeskOrder {
    #[validate(required)]
    pub reference: String,
    pub is_paid: bool,
}

/// The same orders with a form, two of whose actions are offered on an order's own form too.
pub struct Desk;

#[navis::resource(input = StoreDeskOrder, policy = OrderPolicy)]
impl Resource for Desk {
    type Model = Order;

    fn actions(actions: Actions<Order>) -> Actions<Order> {
        actions
            .row(
                Action::new("Ship")
                    .icon(Icon::Truck)
                    .policy(OrderPolicy::ship)
                    .on_record()
                    .run(async |_: RecordContext<User, Order>| Ok(Done::notice("Shipped"))),
            )
            .row(
                Action::new("Remind")
                    .confirm("Remind the buyer of :title?")
                    .on_record()
                    .run(async |_: RecordContext<User, Order>| Ok(Done::notice("Reminded"))),
            )
            .row(Action::new("Refund").run(async |_: RecordContext<User, Order>| Ok(Done::notice("Refunded"))))
    }
}

/// An admin, a clerk, and two orders of which the first is paid.
async fn shop(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            create!(Order {
                reference: "ORD-1",
                is_paid: true
            })
            .await?;
            create!(Order { reference: "ORD-2" }).await?;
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

async fn a_rows_actions_are_its_menu(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 3).await?;
    let page = app.get("/admin/products").acting_as(&admin).await;
    page.assert_ok()
        // Several actions fold into the row's menu, delete last; each sends the row's key.
        .assert_see("<form id=\"nv-row-actions\" method=\"post\"")
        .assert_see_in_order(&[
            "data-key=\"1\"",
            "aria-label=\"More actions\"",
            "formaction=\"/admin/products/actions/reprice\" name=\"records[]\" value=\"1\"",
            "formaction=\"/admin/products/actions/mark-draft\" name=\"records[]\" value=\"1\"",
            "formaction=\"/admin/products/actions/open-the-shop\" name=\"records[]\" value=\"1\"",
            "formaction=\"/admin/products/actions/delete\" name=\"records[]\" value=\"1\"",
        ])
        // A question goes through the panel's dialog, in the record's words; an action that
        // asks something asks it in its own form instead.
        .assert_see("data-confirm=\"Make Product 01 a draft?\" data-confirm-label=\"Mark draft\" data-confirm-color=\"warning\"")
        // The panel's delete says what happens.
        .assert_see("data-confirm=\"Delete Product 01?\" data-confirm-description=\"This record will be deleted permanently.\"")
        .assert_dont_see("data-confirm=\"Reprice Product 01?\"")
        // The bulk actions wait in the bar of the selected rows, delete last.
        .assert_see_in_order(&[
            "id=\"nv-bulk\"",
            "formaction=\"/admin/products/bulk/mark-in-stock\"",
            "formaction=\"/admin/products/bulk/archive\"",
            "formaction=\"/admin/products/bulk/delete\"",
        ])
        .assert_see("data-confirm=\"Archive one product?|Archive :count products?\"")
        .assert_see("data-confirm-description=\"The selected records will be deleted permanently.\"");
    // A draft doesn't offer to become one.
    let html = page.text();
    let draft = html.split("data-key=\"3\"").nth(1).unwrap_or_default();
    let draft = draft.split("</tr>").next().unwrap_or_default();
    assert!(draft.contains("actions/reprice"), "{draft}");
    assert!(!draft.contains("actions/mark-draft"), "{draft}");
    Ok(())
}

async fn an_action_with_a_form_asks_first(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    // From the row: its form, the price starting at the product's own, with its question.
    let page = app
        .post("/admin/products/actions/reprice")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", "/admin/products?sort=name")])
        .await;
    page.assert_ok()
        .assert_see("<title>Reprice · Harbor Supplies</title>")
        .assert_see("<p class=\"nv-action-question\">Reprice Product 01?</p>")
        .assert_dont_see("<p class=\"nv-action-subject\">")
        .assert_see("name=\"price_cents\"")
        .assert_see("value=\"1099\"")
        .assert_see("<input type=\"hidden\" name=\"records[]\" value=\"1\">")
        .assert_see("<input type=\"hidden\" name=\"back\" value=\"/admin/products?sort=name\">");
    // With the script, the same form comes back as a dialog over the table.
    app.post("/admin/products/actions/reprice")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-row-actions")
        .form([("records[]", "1")])
        .await
        .assert_ok()
        .assert_header("HX-Retarget", "#nv-overlay")
        .assert_see("id=\"nv-action-dialog\"")
        .assert_see("hx-post=\"/admin/products/actions/reprice\"");

    // What the input struct refuses comes back with the errors, the record unchanged.
    let invalid = app
        .post("/admin/products/actions/reprice")
        .acting_as(&admin)
        .form([("records[]", "1"), ("_run", "1"), ("price_cents", "0")])
        .await;
    invalid
        .assert_status(422)
        .assert_see("One field needs your attention.")
        .assert_see("The Price cents field must be at least 1.")
        .assert_see("value=\"0\"");
    app.assert_database_has("products", serde_json::json!({ "id": 1, "price_cents": 1099 }))
        .await;
    app.post("/admin/products/actions/reprice")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-action-form")
        .form([("records[]", "1"), ("_run", "1"), ("price_cents", "nonsense")])
        .await
        .assert_status(422)
        .assert_see("id=\"nv-action-form\"");

    // Sent as it should be, it runs and goes back to the table with its notice.
    let done = app
        .post("/admin/products/actions/reprice")
        .acting_as(&admin)
        .form([
            ("records[]", "1"),
            ("_run", "1"),
            ("price_cents", "2500"),
            ("back", "/admin/products?sort=name"),
        ])
        .await;
    done.assert_redirect_to("/admin/products?sort=name");
    app.assert_database_has("products", serde_json::json!({ "id": 1, "price_cents": 2500 }))
        .await;
    app.get("/admin/products")
        .acting_as(&admin)
        .with_cookies_from(&done)
        .await
        .assert_see("Repriced");
    Ok(())
}

async fn a_question_is_a_page_without_the_script(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    // Not answered: the question, with a form that answers it.
    app.post("/admin/products/actions/mark-draft")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_ok()
        .assert_see("<p class=\"nv-action-question\">Make Product 01 a draft?</p>")
        .assert_see("<input type=\"hidden\" name=\"_confirmed\" value=\"1\">")
        .assert_see("<span class=\"nv-btn-label\">Mark draft</span>")
        .assert_dont_see("nv-action-explain");
    // The panel's delete says what happens under its question.
    app.post("/admin/products/actions/delete")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "<p class=\"nv-action-question\">Delete Product 01?</p>",
            "<p class=\"nv-action-explain\">This record will be deleted permanently.</p>",
        ]);
    app.assert_database_has("products", serde_json::json!({ "id": 1, "status": "active" }))
        .await;
    // Answered, by that page or by the script's dialog: it runs.
    let done = app
        .post("/admin/products/actions/mark-draft")
        .acting_as(&admin)
        .form([("records[]", "1"), ("_confirmed", "1")])
        .await;
    done.assert_redirect_to("/admin/products");
    app.assert_database_has("products", serde_json::json!({ "id": 1, "status": "draft" }))
        .await;
    app.get("/admin/products")
        .acting_as(&admin)
        .with_cookies_from(&done)
        .await
        .assert_see("Now a draft")
        .assert_see("\"status\":\"info\"");
    // Hidden for a draft, and refused when sent by hand.
    app.post("/admin/products/actions/mark-draft")
        .acting_as(&admin)
        .form([("records[]", "1"), ("_confirmed", "1")])
        .await
        .assert_forbidden();

    // A bulk question counts the selected records in the language's form.
    app.post("/admin/products/bulk/archive")
        .acting_as(&admin)
        .form([("records[]", "1"), ("records[]", "2")])
        .await
        .assert_ok()
        .assert_see("Archive 2 products?")
        .assert_see("2 records selected");
    Ok(())
}

async fn an_action_answers_the_script_in_place(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    // The table comes back in place, with the notice.
    app.post("/admin/products/bulk/mark-in-stock")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form([
            ("records[]", "1"),
            ("records[]", "2"),
            ("back", "/admin/products?page=1"),
        ])
        .await
        .assert_header_contains("hx-location", "\"path\":\"/admin/products?page=1\"")
        .assert_header_contains("hx-location", "\"target\":\"body\"");
    app.assert_database_has("products", serde_json::json!({ "id": 1, "in_stock": true }))
        .await;
    // Or it goes where the action says, with its notice for the next page of the panel.
    let opened = app
        .post("/admin/products/actions/open-the-shop")
        .acting_as(&admin)
        .form([("records[]", "2")])
        .await;
    opened.assert_redirect_to("/shop/SKU-002");
    app.get("/admin/products")
        .acting_as(&admin)
        .with_cookies_from(&opened)
        .await
        .assert_see("Opened the shop");
    // An action no resource has, or no record selected.
    app.post("/admin/products/actions/fly")
        .acting_as(&admin)
        .form([("records[]", "2")])
        .await
        .assert_not_found();
    app.post("/admin/products/bulk/mark-in-stock")
        .acting_as(&admin)
        .form([("back", "/admin/products")])
        .await
        .assert_redirect_to("/admin/products");
    Ok(())
}

async fn the_policy_decides_who_runs_an_action(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;
    // The admin ships the paid order only; the policy's delete allows cancelling; delete itself
    // is switched off.
    let page = app.get("/admin/orders").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("formaction=\"/admin/orders/actions/ship\" name=\"records[]\" value=\"1\"")
        .assert_dont_see("formaction=\"/admin/orders/actions/ship\" name=\"records[]\" value=\"2\"")
        .assert_see("formaction=\"/admin/orders/actions/cancel\" name=\"records[]\" value=\"2\"")
        .assert_dont_see("actions/delete")
        .assert_dont_see("data-select-all");
    // The clerk may change orders, but shipping and cancelling aren't theirs.
    app.get("/admin/orders")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_dont_see("actions/ship")
        .assert_dont_see("actions/cancel");
    // Sent by hand, the server asks the policy again.
    for (user, order) in [(&clerk, "1"), (&admin, "2")] {
        app.post("/admin/orders/actions/ship")
            .acting_as(user)
            .form([("records[]", order)])
            .await
            .assert_forbidden();
    }
    app.post("/admin/orders/actions/cancel")
        .acting_as(&clerk)
        .form([("records[]", "2")])
        .await
        .assert_forbidden();
    app.assert_database_missing("orders", serde_json::json!({ "reference": "ORD-1-SHIPPED" }))
        .await;
    app.post("/admin/orders/actions/ship")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_redirect_to("/admin/orders");
    app.assert_database_has("orders", serde_json::json!({ "id": 1, "reference": "ORD-1-SHIPPED" }))
        .await;
    Ok(())
}

/// An action that takes long dispatches a job and answers at once.
#[tokio::test]
async fn an_action_may_dispatch_a_job() -> laravel::Result<()> {
    let (app, admin, _) = app(support::sqlite()).await?;
    products(&app, 3).await?;
    let queue = app.scope(async || queue::fake()).await;
    let done = app
        .post("/admin/products/bulk/archive")
        .acting_as(&admin)
        .form([("records[]", "1"), ("records[]", "3"), ("_confirmed", "1")])
        .await;
    done.assert_redirect_to("/admin/products");
    app.scope(async || {
        queue.assert_pushed_where::<ArchiveProducts>(|job| job.ids == [1, 3]);
    })
    .await;
    app.get("/admin/products")
        .acting_as(&admin)
        .with_cookies_from(&done)
        .await
        .assert_see("Archiving has started");
    Ok(())
}

async fn a_bulk_action_runs_once_on_each_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 4).await?;
    let queue = app.scope(async || queue::fake()).await;
    // Sent twice, or written another way, a record is still one record.
    app.post("/admin/products/bulk/archive")
        .acting_as(&admin)
        .form([
            ("records[]", "3"),
            ("records[]", "1"),
            ("records[]", "3"),
            ("records[]", "1"),
            ("records[]", "01"),
            ("_confirmed", "1"),
        ])
        .await
        .assert_redirect_to("/admin/products");
    app.scope(async || {
        queue.assert_pushed_where::<ArchiveProducts>(|job| job.ids == [3, 1]);
        queue.assert_pushed_times::<ArchiveProducts>(1);
    })
    .await;

    // More than the resource takes at once: refused with a word, nothing runs.
    let refused = app
        .post("/admin/products/bulk/archive")
        .acting_as(&admin)
        .form([
            ("records[]", "1"),
            ("records[]", "2"),
            ("records[]", "3"),
            ("records[]", "4"),
            ("_confirmed", "1"),
        ])
        .await;
    refused.assert_redirect_to("/admin/products");
    app.get("/admin/products")
        .acting_as(&admin)
        .with_cookies_from(&refused)
        .await
        .assert_see("Nothing was done: select at most 3 records at a time.")
        .assert_see("\"status\":\"warning\"");
    app.scope(async || queue.assert_pushed_times::<ArchiveProducts>(1))
        .await;
    Ok(())
}

async fn a_record_gone_is_said_so(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 3).await?;
    // A row's record that isn't there, asked about or run: a 404, as the script's notice expects.
    for form in [
        vec![("records[]", "99")],
        vec![("records[]", "99"), ("_confirmed", "1")],
    ] {
        app.post("/admin/products/actions/mark-draft")
            .acting_as(&admin)
            .form(form)
            .await
            .assert_not_found();
    }
    app.post("/admin/products/actions/reprice")
        .acting_as(&admin)
        .form([("records[]", "nonsense")])
        .await
        .assert_not_found();
    app.get("/admin/products/99/edit")
        .acting_as(&admin)
        .await
        .assert_not_found();

    // Of the selected rows, those still there run; the rest are counted.
    let done = app
        .post("/admin/products/bulk/mark-in-stock")
        .acting_as(&admin)
        .form([("records[]", "1"), ("records[]", "98"), ("records[]", "99")])
        .await;
    done.assert_redirect_to("/admin/products");
    app.assert_database_has("products", serde_json::json!({ "id": 1, "in_stock": true }))
        .await;
    app.get("/admin/products")
        .acting_as(&admin)
        .with_cookies_from(&done)
        .await
        .assert_see("In stock")
        .assert_see("2 selected records are gone: someone may have deleted them.");
    // None of them there: nothing to ask, only the word why.
    let none = app
        .post("/admin/products/bulk/archive")
        .acting_as(&admin)
        .form([("records[]", "99")])
        .await;
    none.assert_redirect_to("/admin/products");
    app.get("/admin/products")
        .acting_as(&admin)
        .with_cookies_from(&none)
        .await
        .assert_see("One selected record is gone: someone may have deleted it.");
    Ok(())
}

async fn a_table_places_its_rows_actions(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    let page = app.get("/admin/ledger").acting_as(&admin).await;
    page.assert_ok()
        // The first action that doesn't say where it goes is a button with its label; on a
        // phone it folds into the menu, which holds the rest, delete last.
        .assert_see_in_order(&[
            "data-key=\"1\"",
            "formaction=\"/admin/ledger/actions/remind\" name=\"records[]\" value=\"1\" class=\"nv-row-action\" data-inline data-style=\"label-button\"",
            "<span>Remind</span>",
            "aria-label=\"More actions\"",
            "formaction=\"/admin/ledger/actions/remind\" name=\"records[]\" value=\"1\" class=\"nv-dd-item\" role=\"menuitem\" tabindex=\"-1\" data-color=\"gray\" data-folded",
            "formaction=\"/admin/ledger/actions/ship\" name=\"records[]\" value=\"1\" class=\"nv-dd-item\"",
            "formaction=\"/admin/ledger/actions/refund\" name=\"records[]\" value=\"1\" class=\"nv-dd-item\"",
            "formaction=\"/admin/ledger/actions/delete\" name=\"records[]\" value=\"1\" class=\"nv-dd-item\"",
        ])
        .assert_dont_see("formaction=\"/admin/ledger/actions/ship\" name=\"records[]\" value=\"1\" class=\"nv-row-action\"")
        // A row without the first action keeps its place, so the buttons line up; the next
        // action doesn't move up into it.
        .assert_see_in_order(&[
            "data-key=\"2\"",
            "class=\"nv-row-action nv-row-slot\" data-inline data-style=\"label-button\" aria-hidden=\"true\"",
            "<span>Remind</span>",
            "aria-label=\"More actions\"",
            "formaction=\"/admin/ledger/actions/refund\" name=\"records[]\" value=\"2\" class=\"nv-dd-item\"",
        ])
        .assert_dont_see("formaction=\"/admin/ledger/actions/refund\" name=\"records[]\" value=\"2\" class=\"nv-row-action\"")
        .assert_dont_see("formaction=\"/admin/ledger/actions/remind\" name=\"records[]\" value=\"2\"");
    Ok(())
}

async fn a_records_form_offers_its_actions(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    // The paid order may be shipped: Ship, Remind and Delete are one "⋯" menu, Delete last;
    // Refund stays in the table.
    app.get("/admin/desk/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<form method=\"post\" action=\"/admin/desk\" id=\"nv-record-actions\"")
        .assert_see("<input type=\"hidden\" name=\"back\" value=\"/admin/desk/1/edit\">")
        .assert_see_in_order(&[
            "aria-label=\"More actions\"",
            "form=\"nv-record-actions\" formaction=\"/admin/desk/actions/ship\" name=\"records[]\" value=\"1\"",
            "form=\"nv-record-actions\" formaction=\"/admin/desk/actions/remind\" name=\"records[]\" value=\"1\"",
            "data-confirm=\"Remind the buyer of ORD-1?\"",
            "form=\"nv-delete-record\"",
        ])
        .assert_dont_see("formaction=\"/admin/desk/actions/refund\"");
    // The unpaid one may not be shipped, so its menu holds Remind and Delete.
    app.get("/admin/desk/2/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("formaction=\"/admin/desk/actions/remind\" name=\"records[]\" value=\"2\"")
        .assert_dont_see("formaction=\"/admin/desk/actions/ship\"");
    // Run from the form, an action comes back to the record's page, and from any other page of
    // the panel to that one; an address out of the panel leads to the resource's table.
    app.post("/admin/desk/actions/ship")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", "/admin/desk/1/edit")])
        .await
        .assert_redirect_to("/admin/desk/1/edit");
    app.post("/admin/desk/actions/ship")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", "/admin/ledger/1/edit")])
        .await
        .assert_redirect_to("/admin/ledger/1/edit");
    app.post("/admin/desk/actions/ship")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", "/elsewhere")])
        .await
        .assert_redirect_to("/admin/desk");
    Ok(())
}

on_each_database! {
    a_records_form_offers_its_actions => "navis_actions_9",
    a_table_places_its_rows_actions => "navis_actions_8",
    a_record_gone_is_said_so => "navis_actions_7",
    a_bulk_action_runs_once_on_each_record => "navis_actions_6",
    a_rows_actions_are_its_menu => "navis_actions_1",
    an_action_with_a_form_asks_first => "navis_actions_2",
    a_question_is_a_page_without_the_script => "navis_actions_3",
    an_action_answers_the_script_in_place => "navis_actions_4",
    the_policy_decides_who_runs_an_action => "navis_actions_5",
}

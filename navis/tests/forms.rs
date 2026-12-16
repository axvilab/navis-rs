mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::create;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use navis::Language;
use navis::{Form, Place, Resource};
use serde_json::json;
use support::{Order, OrderPolicy, Product, User, app, app_with, on_each_database, products};

/// What the product form may write. `sku` isn't here, so a form can never change it.
#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required, max_length(40))]
    pub name: String,
    #[validate(min_value(0))]
    pub price_cents: i64,
    #[validate(one_of(["active", "draft"]))]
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
            .description("Stock and dates.")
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
    pub ships_at: Option<Timestamp>,
}

pub struct Orders;

/// Orders open in a window to create and in a drawer to edit, and are called by their reference.
#[navis::resource(input = StoreOrder, policy = OrderPolicy)]
impl Resource for Orders {
    type Model = Order;

    fn title(order: &Order) -> String {
        format!("Order {}", order.reference)
    }

    fn form(form: Form<Order>) -> Form<Order> {
        form.create_in(Place::Modal).edit_in(Place::Drawer)
    }
}

/// No input struct: the users can be seen and deleted, not created or edited.
pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

/// A product whose notes are kept like a code to open it: the input reads them as a password.
#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreLockedProduct {
    #[validate(required)]
    pub name: String,
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
    #[fill(skip)]
    pub notes: Option<laravel::hash::Password>,
}

pub struct LockedProducts;

#[navis::resource(input = StoreLockedProduct)]
impl Resource for LockedProducts {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("locked-products");

    fn form(form: Form<Product>) -> Form<Product> {
        // Drawn as a box of several lines, it is still a password. Its dialog stays put and
        // nothing asks about changes.
        form.field(Product::notes)
            .textarea()
            .close_on_click_away(false)
            .warn_unsaved(false)
    }
}

async fn a_password_is_never_filled_in(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        create!(Product {
            name: "Safe",
            sku: "SAFE-1",
            price_cents: 100,
            status: "active",
            notes: "open-sesame",
        })
        .await
    })
    .await?;
    app.get("/admin/locked-products/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("name=\"notes\"")
        .assert_dont_see("open-sesame");
    Ok(())
}

async fn the_form_has_a_field_for_each_field_of_the_input(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/orders")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/orders/create\"")
        .assert_see("Order: new record");

    app.get("/admin/orders/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<title>Order: new record · Harbor Supplies</title>")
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
        .assert_see("nv-field-error")
        // Each message names the field by its label, not by its name in the input.
        .assert_see("The Name field is required.")
        .assert_see("The Price field must be at least 0.")
        .assert_see("The selected Status is invalid.")
        .assert_dont_see("price cents");
    Ok(())
}

/// A form sent back in a dialog says what is wrong in the reader's language, of each field by
/// its label there.
async fn what_is_wrong_is_said_in_the_readers_language(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || Product::with_sku("Rope").await).await?;
    from_dialog(app.post("/admin/products/1").acting_as(&admin), "nv-dialog-form")
        .header("accept-language", "uk")
        .form([
            ("name", ""),
            ("price_cents", "-5"),
            ("status", "active"),
            ("in_stock", "0"),
        ])
        .await
        .assert_unprocessable()
        .assert_see("Поле «Назва» обов’язкове.")
        .assert_see("Поле «Price» має бути не менше 0.")
        .assert_dont_see("The name field");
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
        .assert_see("<title>Edit Product 02 · Harbor Supplies</title>")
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
    let (app, admin, _) = app(connection).await?;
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

    // The dashboard counts the orders for both, and offers to create one only to the admin.
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["href=\"/admin/orders\"", "<span class=\"nv-shortcut-count\">1</span>"])
        .assert_see("href=\"/admin/orders/create\"");
    app.get("/admin")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_see_in_order(&["href=\"/admin/orders\"", "<span class=\"nv-shortcut-count\">1</span>"])
        .assert_dont_see("/admin/orders/create");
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

/// A request the script sends from a dialog.
fn from_dialog(request: TestRequest, target: &str) -> TestRequest {
    request
        .header("hx-request", "true")
        .header("hx-target", target)
        .header("hx-current-url", "http://localhost/admin/orders?sort=reference")
}

async fn forms_open_where_the_resource_says(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.scope(async || create!(Order { reference: "ORD-1" }).await).await?;

    // The openers fetch the form into the overlay; their address still leads to its page.
    app.get("/admin/orders")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/orders/create\"")
        .assert_see("hx-get=\"/admin/orders/create\"")
        .assert_see("hx-get=\"/admin/orders/1/edit\" hx-target=\"#nv-overlay\"")
        .assert_see("<div id=\"nv-overlay\"></div>");
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_see("href=\"/admin/products/1/edit\" hx-target=\"body\"")
        .assert_dont_see("hx-get=\"/admin/products/create\"");

    let window = from_dialog(app.get("/admin/orders/create").acting_as(&admin), "nv-overlay").await;
    window
        .assert_ok()
        .assert_see("<dialog class=\"nv-modal\" id=\"nv-form-dialog\"")
        .assert_see("data-open-on-load")
        .assert_see("Order: new record")
        .assert_see("id=\"nv-dialog-form\" hx-post=\"/admin/orders\"")
        .assert_see("name=\"back\" value=\"/admin/orders?sort=reference\"")
        .assert_see("data-modal-close")
        .assert_dont_see("<html")
        .assert_dont_see("nv-sidebar");

    from_dialog(app.get("/admin/orders/1/edit").acting_as(&admin), "nv-overlay")
        .await
        .assert_ok()
        .assert_see("is-slide-over")
        .assert_see("value=\"ORD-1\"")
        .assert_see("hx-post=\"/admin/orders/1\"")
        // Delete sits in the drawer's header, beside its close button, not among Save and Cancel.
        .assert_see_in_order(&[
            "<header class=\"nv-modal-header is-sticky\">",
            "nv-modal-header-actions",
            "form=\"nv-dialog-delete-record\"",
            "data-modal-close",
            "id=\"nv-dialog-form\"",
        ]);

    // Without the script, the same address is a page.
    app.get("/admin/orders/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<html")
        .assert_dont_see("id=\"nv-dialog-form\"");
    Ok(())
}

async fn a_dialog_shows_its_errors_in_place(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || create!(Order { reference: "ORD-1" }).await).await?;

    let refused = from_dialog(app.post("/admin/orders").acting_as(&admin), "nv-dialog-form")
        .form([
            ("reference", ""),
            ("is_paid", "0"),
            ("back", "/admin/orders?sort=reference"),
        ])
        .await;
    refused
        .assert_unprocessable()
        .assert_see("id=\"nv-dialog-form\"")
        .assert_see("nv-field-error")
        .assert_see("One field needs your attention.")
        // The summary names the field and leads to it.
        .assert_see("<li><a href=\"#nv-field-reference\">Reference</a></li>")
        .assert_see("value=\"/admin/orders?sort=reference\"");
    app.assert_database_count("orders", 1).await;

    from_dialog(app.post("/admin/orders/1").acting_as(&admin), "nv-dialog-form")
        .form([("reference", ""), ("is_paid", "1")])
        .await
        .assert_unprocessable()
        .assert_see("is-slide-over")
        .assert_see("nv-field-error");
    app.assert_database_has("orders", json!({ "id": 1, "reference": "ORD-1", "is_paid": false }))
        .await;
    Ok(())
}

async fn a_saved_dialog_brings_back_the_table_it_came_from(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let saved = from_dialog(app.post("/admin/orders").acting_as(&admin), "nv-dialog-form")
        .form([
            ("reference", "ORD-9"),
            ("is_paid", "0"),
            ("back", "/admin/orders?sort=reference&page=2"),
        ])
        .await;
    saved
        .assert_ok()
        .assert_header_contains("hx-location", "\"path\":\"/admin/orders?sort=reference&page=2\"")
        .assert_header_contains("hx-location", "\"target\":\"body\"")
        // The table under the dialog stays where it was scrolled to.
        .assert_header_contains("hx-location", "\"swap\":\"morph:innerHTML\"");
    app.assert_database_has("orders", json!({ "reference": "ORD-9" })).await;
    app.get("/admin/orders")
        .acting_as(&admin)
        .with_cookies_from(&saved)
        .await
        .assert_see("Created");

    // Only this resource's table: another address falls back to the plain table.
    for back in [
        "https://evil.example/admin/orders",
        "/admin/products",
        "/admin/orders/1/edit",
        "//evil.example",
    ] {
        from_dialog(app.post("/admin/orders/1").acting_as(&admin), "nv-dialog-form")
            .form([("reference", "ORD-10"), ("is_paid", "0"), ("back", back)])
            .await
            .assert_ok()
            .assert_header_contains("hx-location", "\"path\":\"/admin/orders\"");
    }
    Ok(())
}

async fn forms_speak_the_language_of_the_request(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("<span class=\"nv-btn-label\">Товар: новий запис</span>")
        .assert_dont_see("product:")
        .assert_dont_see(">product");
    app.get("/admin/products/create")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("<title>Товар: новий запис · Harbor Supplies</title>")
        .assert_see(">Назва<");
    Ok(())
}

async fn records_are_called_by_their_names(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.scope(async || create!(Order { reference: "ORD-7" }).await).await?;

    // By default, by a column that usually names a record; else by the key.
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_see("data-confirm=\"Delete Product 01?\"");
    app.get("/admin/users")
        .acting_as(&admin)
        .await
        .assert_see("data-confirm=\"Delete Demo Admin?\"")
        .assert_see("data-confirm=\"Delete Casey Customer?\"");
    app.get("/admin/users")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_see("data-confirm=\"Видалити «Casey Customer»?\"");

    // As the resource says.
    app.get("/admin/orders")
        .acting_as(&admin)
        .await
        .assert_see("data-confirm=\"Delete Order ORD-7?\"");
    app.get("/admin/orders/1/edit")
        .acting_as(&admin)
        .await
        .assert_see("<title>Edit Order ORD-7 · Harbor Supplies</title>");
    Ok(())
}

async fn an_edit_form_offers_to_delete_what_the_user_may_delete(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        create!(Order { reference: "ORD-1" }).await?;
        create!(Order {
            reference: "ORD-2",
            is_paid: true
        })
        .await
    })
    .await?;
    app.get("/admin/orders/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        // In the page's header, beside its title, and outlined in the colour of danger; the form
        // below keeps only Save and Cancel.
        .assert_see_in_order(&[
            "<header class=\"nv-page-header\">",
            "<h1 class=\"nv-page-title\">",
            "data-variant=\"outlined\" data-color=\"danger\"",
            "form=\"nv-delete-record\"",
            "</header>",
            "id=\"nv-page-form\"",
            "class=\"nv-form-actions\"",
            "</form>",
            "id=\"nv-delete-record\" hidden",
        ])
        .assert_see("data-confirm=\"Delete Order ORD-1?\"")
        .assert_see("<form method=\"post\" action=\"/admin/orders/actions/delete\" id=\"nv-delete-record\" hidden>")
        .assert_see("name=\"records[]\" value=\"1\"");
    // The policy keeps paid orders.
    app.get("/admin/orders/2/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("nv-delete-record");
    // A new record has nothing to delete.
    app.get("/admin/orders/create")
        .acting_as(&admin)
        .await
        .assert_dont_see("nv-delete-record");
    Ok(())
}

async fn create_another_opens_the_form_again(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_see("name=\"_another\" value=\"1\"");
    let again = app
        .post("/admin/orders")
        .acting_as(&admin)
        .form([
            ("reference", "ORD-4"),
            ("is_paid", "0"),
            ("_another", "1"),
            ("back", "/admin/orders?sort=reference"),
        ])
        .await;
    again.assert_redirect_to("/admin/orders/create?back=%2Fadmin%2Forders%3Fsort%3Dreference");
    app.get("/admin/orders/create?back=%2Fadmin%2Forders%3Fsort%3Dreference")
        .acting_as(&admin)
        .with_cookies_from(&again)
        .await
        .assert_ok()
        .assert_see("Created")
        .assert_see("name=\"back\" value=\"/admin/orders?sort=reference\"");

    // In a dialog, the empty form comes back in place, with the notice.
    let in_place = from_dialog(app.post("/admin/orders").acting_as(&admin), "nv-dialog-form")
        .form([("reference", "ORD-5"), ("is_paid", "0"), ("_another", "1")])
        .await;
    in_place
        .assert_ok()
        .assert_see("id=\"nv-dialog-form\"")
        .assert_dont_see("value=\"ORD-5\"")
        .assert_header_contains("hx-trigger", "navis:notify")
        .assert_header_contains("hx-trigger", "Created");
    // A notice in another language still fits in the header.
    from_dialog(app.post("/admin/orders").acting_as(&admin), "nv-dialog-form")
        .header("accept-language", "uk")
        .form([("reference", "ORD-6"), ("is_paid", "0"), ("_another", "1")])
        .await
        .assert_ok()
        .assert_header_contains("hx-trigger", "\\u0421\\u0442\\u0432\\u043e\\u0440\\u0435\\u043d\\u043e");
    app.assert_database_count("orders", 3).await;
    Ok(())
}

async fn moments_are_written_on_the_panels_clock(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    // The field's own type says it is a moment, so even the first record gets the date-and-time
    // control, on the panel's clock (Kyiv).
    app.get("/admin/orders/create")
        .acting_as(&admin)
        .await
        .assert_see("name=\"ships_at\" id=\"nv-field-ships_at\" type=\"datetime-local\"");
    from_dialog(app.post("/admin/orders").acting_as(&admin), "nv-dialog-form")
        .form([("reference", "ORD-1"), ("is_paid", "0"), ("ships_at", "")])
        .await
        .assert_ok();

    app.post("/admin/orders/1")
        .acting_as(&admin)
        .form([
            ("reference", "ORD-1"),
            ("is_paid", "0"),
            ("ships_at", "2026-12-04T10:30"),
        ])
        .await
        .assert_redirect_to("/admin/orders");
    let order = app.scope(async || Order::find(1).await).await?.expect("the order");
    assert_eq!(order.ships_at, Some("2026-12-04T08:30:00Z".parse::<Timestamp>()?));
    app.get("/admin/orders/1/edit")
        .acting_as(&admin)
        .await
        .assert_see("type=\"datetime-local\"")
        .assert_see("value=\"2026-12-04T10:30\"");

    // A moment with its own zone is read as it is.
    app.post("/admin/orders/1")
        .acting_as(&admin)
        .form([
            ("reference", "ORD-1"),
            ("is_paid", "0"),
            ("ships_at", "2026-12-05T00:00:00Z"),
        ])
        .await
        .assert_redirect_to("/admin/orders");
    let order = app.scope(async || Order::find(1).await).await?.expect("the order");
    assert_eq!(order.ships_at, Some("2026-12-05T00:00:00Z".parse::<Timestamp>()?));

    // A form sent back with what is wrong shows the moment as it was typed, not in UTC.
    from_dialog(app.post("/admin/orders/1").acting_as(&admin), "nv-dialog-form")
        .form([("reference", ""), ("is_paid", "0"), ("ships_at", "2026-12-06T09:15")])
        .await
        .assert_status(422)
        .assert_see("value=\"2026-12-06T09:15\"");
    Ok(())
}

async fn a_page_form_goes_back_to_the_table_it_came_from(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    app.get("/admin/products/2/edit")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/products?sort=name&page=2")
        .await
        .assert_ok()
        .assert_see("name=\"back\" value=\"/admin/products?sort=name&amp;page=2\"")
        .assert_see("href=\"/admin/products?sort=name&amp;page=2\"");

    let form = [
        ("name", "Hawser"),
        ("price_cents", "100"),
        ("status", "active"),
        ("in_stock", "0"),
    ];
    let mut sent = form.to_vec();
    sent.push(("back", "/admin/products?sort=name&page=2"));
    app.post("/admin/products/2")
        .acting_as(&admin)
        .form(sent)
        .await
        .assert_redirect_to("/admin/products?sort=name&page=2");
    let mut planted = form.to_vec();
    planted.push(("back", "https://evil.example/admin/products"));
    app.post("/admin/products/2")
        .acting_as(&admin)
        .form(planted)
        .await
        .assert_redirect_to("/admin/products");

    // The address names the table when the browser doesn't say where it came from.
    app.get("/admin/products/2/edit?back=%2Fadmin%2Fproducts%3Fsort%3Dname")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("name=\"back\" value=\"/admin/products?sort=name\"");
    Ok(())
}

/// What no redirect can carry, a line break or a letter a browser writes encoded, is no table to
/// go back to: the save and the action are done, and lead to the plain table.
async fn an_address_no_redirect_carries_is_not_gone_back_to(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 3).await?;
    for (key, back) in [
        ("1", "/admin/products?search=a\nb"),
        ("2", "/admin/products?search=\u{44f}"),
        ("3", "/admin/products/3\r\nx/edit"),
    ] {
        app.post(format!("/admin/products/{key}"))
            .acting_as(&admin)
            .form([
                ("name", "Hawser"),
                ("price_cents", "100"),
                ("status", "active"),
                ("in_stock", "0"),
                ("back", back),
            ])
            .await
            .assert_redirect_to("/admin/products");
        app.post("/admin/products/actions/delete")
            .acting_as(&admin)
            .form([("records[]", key), ("_confirmed", "1"), ("back", back)])
            .await
            .assert_redirect_to("/admin/products");
    }
    app.assert_database_count("products", 0).await;
    Ok(())
}

/// A language's own phrase for creating a record wins; else every language names the record
/// and "new record", which reads right whatever the language does to nouns.
async fn create_buttons_name_the_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app_with(connection, |panel| {
        panel
            .translations(Language::En, r#"{ "Create order": "Place an order" }"#)
            .translations(Language::De, r#"{ "Create order": "Bestellung anlegen" }"#)
    })
    .await?;
    let page = async |lang: &str, path: &str| app.get(path).acting_as(&admin).header("accept-language", lang).await;
    page("en", "/admin/orders").await.assert_see("Place an order");
    page("en", "/admin/orders/create")
        .await
        .assert_see("<title>Place an order · Harbor Supplies</title>");
    page("de", "/admin/orders").await.assert_see("Bestellung anlegen");
    // German's phrase isn't borrowed by another language.
    page("uk", "/admin/orders").await.assert_see("Order: новий запис");
    page("en", "/admin/products").await.assert_see("Product: new record");
    for (lang, label) in [
        ("uk", "Товар: новий запис"),
        ("de", "Product: neuer Datensatz"),
        ("es", "Product: nuevo registro"),
        ("fr", "Product : nouvel enregistrement"),
        ("it", "Product: nuovo record"),
        ("ja", "Product: 新規レコード"),
        ("nl", "Product: nieuw record"),
        ("pl", "Product: nowy rekord"),
        ("pt-BR", "Product: novo registro"),
        ("tr", "Product: yeni kayıt"),
        ("zh-CN", "Product: 新记录"),
    ] {
        page(lang, "/admin/products/create")
            .await
            .assert_see(&format!("<title>{label} · Harbor Supplies</title>"));
    }
    Ok(())
}

/// A click beside a dialog closes it, and leaving a form with changes asks first: on its page
/// whether to leave, in a dialog whether to close; unless the form says not to.
async fn dialogs_close_beside_them_and_forms_ask_before_changes_are_lost(
    connection: ConnectionConfig,
) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || create!(Order { reference: "ORD-1" }).await).await?;
    from_dialog(app.get("/admin/orders/1/edit").acting_as(&admin), "nv-overlay")
        .await
        .assert_ok()
        .assert_see("data-close-on-backdrop")
        .assert_see("data-unsaved-alert=\"You have unsaved changes. Close without saving?\"")
        .assert_see("data-unsaved-description=\"Your changes will be lost.\"")
        .assert_see("data-unsaved-label=\"Close without saving\"");
    app.get("/admin/orders/1/edit")
        .acting_as(&admin)
        .await
        .assert_see("data-unsaved-alert=\"You have unsaved changes. Leave this page?\"")
        .assert_see("data-unsaved-label=\"Leave without saving\"");
    from_dialog(app.get("/admin/locked-products/create").acting_as(&admin), "nv-overlay")
        .await
        .assert_ok()
        .assert_dont_see("data-close-on-backdrop")
        .assert_dont_see("data-unsaved-alert");
    Ok(())
}

/// The panel may keep every dialog open on a click beside it and stop asking about changes.
async fn the_panel_may_turn_both_off(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app_with(connection, |panel| panel.close_on_click_away(false).warn_unsaved(false)).await?;
    app.scope(async || create!(Order { reference: "ORD-1" }).await).await?;
    from_dialog(app.get("/admin/orders/1/edit").acting_as(&admin), "nv-overlay")
        .await
        .assert_ok()
        .assert_dont_see("data-close-on-backdrop")
        .assert_dont_see("data-unsaved-alert");
    app.get("/admin/orders/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("data-unsaved-alert");
    Ok(())
}

on_each_database! {
    what_is_wrong_is_said_in_the_readers_language => "navis_forms_messages",
    create_buttons_name_the_record => "navis_forms_16",
    a_password_is_never_filled_in => "navis_forms_password",
    the_form_has_a_field_for_each_field_of_the_input => "navis_forms_1",
    a_valid_form_creates_a_record => "navis_forms_2",
    an_invalid_form_comes_back_with_what_was_typed => "navis_forms_3",
    the_edit_form_shows_the_record_and_saves_it => "navis_forms_4",
    a_resource_without_an_input_has_no_form => "navis_forms_5",
    the_policy_decides_who_creates_and_edits => "navis_forms_6",
    forms_open_where_the_resource_says => "navis_forms_7",
    a_dialog_shows_its_errors_in_place => "navis_forms_8",
    a_saved_dialog_brings_back_the_table_it_came_from => "navis_forms_9",
    a_page_form_goes_back_to_the_table_it_came_from => "navis_forms_10",
    an_address_no_redirect_carries_is_not_gone_back_to => "navis_forms_back",
    forms_speak_the_language_of_the_request => "navis_forms_11",
    records_are_called_by_their_names => "navis_forms_12",
    an_edit_form_offers_to_delete_what_the_user_may_delete => "navis_forms_13",
    create_another_opens_the_form_again => "navis_forms_14",
    moments_are_written_on_the_panels_clock => "navis_forms_15",
    dialogs_close_beside_them_and_forms_ask_before_changes_are_lost => "navis_forms_17",
    the_panel_may_turn_both_off => "navis_forms_18",
}

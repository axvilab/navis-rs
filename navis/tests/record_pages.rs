//! A record's own page: its values read only, laid out like its form, each as the table shows
//! it; the eye on rows and a click on a row open it; the policy's `view` decides who reads it.
mod support;

use laravel::db::Builder;
use laravel::model::create;
use laravel::testing::prelude::*;
use navis::{
    Action, Actions, Color, Currency, Done, Empty, Form, Icon, LabelPosition, Place, RecordContext, RecordView,
    Resource, RowActions, Table, ViewStyle,
};
use support::{Order, OrderPolicy, Product, User, app, app_with, products, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
    pub notes: Option<String>,
}

/// Products: the page follows the form, its sections and its money; the notes are Markdown.
pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .sortable()
            .helper(|_| "Ships today".to_owned())
            .column(Product::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .column(Product::in_stock)
    }

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
            .field(Product::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .section("Availability")
            .field(Product::in_stock)
            .section("Notes")
            .field(Product::notes)
            .markdown()
    }
}

/// Orders, without a form: the page shows the table's columns. Admins read them; clerks see the
/// table only.
pub struct Orders;

#[navis::resource(policy = OrderPolicy)]
impl Resource for Orders {
    type Model = Order;
}

/// The same orders, without their own page, in a drawer where it would open.
pub struct Archive;

#[navis::resource]
impl Resource for Archive {
    type Model = Order;
    const SLUG: Option<&'static str> = Some("archive");

    fn actions(actions: Actions<Order>) -> Actions<Order> {
        actions.without_view()
    }
}

/// Orders again, laid out by the resource itself, opening in a drawer.
pub struct Ledger;

#[navis::resource]
impl Resource for Ledger {
    type Model = Order;
    const SLUG: Option<&'static str> = Some("ledger");

    fn view(view: RecordView<Order>) -> RecordView<Order> {
        view.open_in(Place::Drawer)
            .section("Paid")
            .detail(Order::is_paid)
            .detail(Order::reference)
            .label("Number")
    }
}

/// Orders once more, each value dressed by the page.
pub struct Journal;

#[navis::resource]
impl Resource for Journal {
    type Model = Order;
    const SLUG: Option<&'static str> = Some("journal");

    fn view(view: RecordView<Order>) -> RecordView<Order> {
        view.label_position(LabelPosition::Inline)
            .detail(Order::reference)
            .label("Number")
            .label_position(LabelPosition::Above)
            .prefix("No.")
            .suffix("(paper)")
            .hint("Printed")
            .helper("As on the invoice.")
            .copyable()
            .link(|order: &Order| format!("https://shop.example.com/orders/{}", order.reference))
            .new_tab()
            .tooltip(|order: &Order| format!("Order {}", order.reference))
            .icon(Icon::Receipt)
            .color(Color::Success)
            .section("Shipping")
            .collapsed()
            .aside()
            .detail(Order::ships_at)
            .placeholder("Not yet")
            .detail(Order::is_paid)
            .label_position(LabelPosition::Hidden)
    }
}

/// Orders, their page leaving out empty values, but for one.
pub struct Tally;

#[navis::resource]
impl Resource for Tally {
    type Model = Order;
    const SLUG: Option<&'static str> = Some("tally");

    fn view(view: RecordView<Order>) -> RecordView<Order> {
        view.empty(Empty::Hide)
            .detail(Order::reference)
            .detail(Order::ships_at)
            .detail(Order::is_paid)
            .empty(Empty::Placeholder)
    }
}

/// Products again, edited in a drawer: their page opens in one too, as the form disabled.
pub struct Catalog;

#[navis::resource(input = StoreProduct)]
impl Resource for Catalog {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("catalog");

    fn form(form: Form<Product>) -> Form<Product> {
        form.edit_in(Place::Drawer).field(Product::name)
    }

    fn view(view: RecordView<Product>) -> RecordView<Product> {
        view.style(ViewStyle::DisabledForm)
    }
}

/// Active products only, with an action on each product's page that makes it a draft: gone from
/// the user's view once it ran.
pub struct Shelf;

#[navis::resource(input = StoreProduct)]
impl Resource for Shelf {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("shelf");

    fn query(query: Builder<Product>, _user: &User) -> Builder<Product> {
        query.filter(Product::status.eq("active"))
    }

    fn table(table: Table<Product>) -> Table<Product> {
        table.column(Product::name).row_actions(RowActions::Inline)
    }

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(
                Action::new("Shelve")
                    .on_record()
                    .run(async |cx: RecordContext<User, Product>| {
                        let mut product = cx.into_record();
                        product.update().status("draft".to_owned()).await?;
                        Ok(Done::notice("Shelved"))
                    }),
            )
            .row(
                Action::new("Polish")
                    .on_record()
                    .run(async |_: RecordContext<User, Product>| Ok(Done::notice("Polished"))),
            )
    }
}

async fn order(app: &Application) -> laravel::Result<()> {
    app.scope(async || {
        create!(Order {
            reference: "R-1",
            is_paid: true,
        })
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await
}

async fn clerk(app: &Application) -> laravel::Result<User> {
    app.scope(async || {
        create!(User {
            name: "Cleo Clerk",
            email: "clerk@example.com",
            is_clerk: true,
            password: "demo-password",
        })
        .await
    })
    .await
}

/// The values as the table shows them, in the form's sections, with Edit and Delete in the
/// header.
#[tokio::test]
async fn a_record_has_its_own_page() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 2).await?;
    app.scope(async || {
        let mut product = Product::find(1).await?.expect("product 1");
        product.update().notes(Some("**Strong** rope".to_owned())).await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    app.get("/admin/products/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<title>Product 01 · Harbor Supplies</title>")
        .assert_see_in_order(&[
            "<dt>Name</dt>",
            "Product 01",
            "<dt>Price</dt>",
            "$10.99",
            "Availability",
            "<dt>In stock</dt>",
            "Notes",
            "<strong>Strong</strong> rope",
        ])
        .assert_dont_see("Ships today")
        // Each label is above its value, as no `label_position` says otherwise.
        .assert_dont_see("data-label=\"\"")
        .assert_see("href=\"/admin/products/1/edit\"")
        .assert_see("id=\"nv-delete-record\"")
        .assert_see("href=\"/admin/products\"");
    // The line a column gives under its value stays in the table: the page shows each value as
    // an entry of its own.
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_see("Ships today");
    // Its form's breadcrumbs lead back to it, and its form back to it after saving.
    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .header("Referer", "http://localhost/admin/products/1")
        .await
        .assert_ok()
        .assert_see_in_order(&["href=\"/admin/products\"", "href=\"/admin/products/1\"", "Edit"])
        .assert_see("name=\"back\" value=\"/admin/products/1\"");
    // A record that isn't there is a 404, and the words of the table's own pages aren't keys.
    app.get("/admin/products/99").acting_as(&admin).await.assert_not_found();
    Ok(())
}

/// The first item of a row's menu opens the record's page, and so does a click on the row; the
/// next one opens the form. Neither is a button beside the menu too.
#[tokio::test]
async fn rows_open_the_records_page() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "aria-label=\"More actions\"",
            "data-row-link href=\"/admin/products/1\"",
            "<span class=\"nv-dd-label\">View</span>",
            "href=\"/admin/products/1/edit\"",
            "<span class=\"nv-dd-label\">Edit</span>",
        ])
        .assert_dont_see("aria-label=\"View\"")
        .assert_dont_see("aria-label=\"Edit\"");
    // A table that asks for buttons has both, and doesn't say them again in its menu.
    app.get("/admin/shelf")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "data-row-link href=\"/admin/shelf/1\"",
            "aria-label=\"View\"",
            "href=\"/admin/shelf/1/edit\"",
            "aria-label=\"Edit\"",
        ])
        .assert_dont_see("<span class=\"nv-dd-label\">View</span>");
    Ok(())
}

/// Without a form the page shows the table's columns. The policy's `view` decides: a clerk
/// sees the orders' table, without an eye, and the page is a 403.
#[tokio::test]
async fn the_policy_decides_who_reads_a_record() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    order(&app).await?;
    let clerk = clerk(&app).await?;
    app.get("/admin/orders/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["<dt>Reference</dt>", "R-1", "<dt>Is paid</dt>"]);
    app.get("/admin/orders/1").acting_as(&clerk).await.assert_forbidden();
    app.get("/admin/orders")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_see("R-1")
        .assert_dont_see("href=\"/admin/orders/1\"");
    Ok(())
}

/// `without_view` takes the page and the eye away; `fn view` lays the page out its own way.
#[tokio::test]
async fn a_resource_shapes_or_drops_its_page() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    order(&app).await?;
    app.get("/admin/archive/1").acting_as(&admin).await.assert_not_found();
    app.get("/admin/archive")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("href=\"/admin/archive/1\"");
    app.get("/admin/ledger/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["Paid", "<dt>Is paid</dt>", "<dt>Number</dt>", "R-1"])
        .assert_dont_see("<dt>Ships at</dt>");
    // In a drawer when the script asks from the table; a page of its own without it.
    app.get("/admin/ledger")
        .acting_as(&admin)
        .await
        .assert_see("hx-get=\"/admin/ledger/1\" hx-target=\"#nv-overlay\"");
    app.get("/admin/ledger/1")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .await
        .assert_ok()
        .assert_see("id=\"nv-record-dialog\"")
        .assert_see("is-slide-over")
        .assert_see("<header class=\"nv-modal-header is-sticky\">")
        .assert_dont_see("nv-sidebar");
    Ok(())
}

/// Opened from the table, a record's page leads to the records before and after it there, in
/// the table's search, filters, sort and pages, by links and by ← and →, and back to the table
/// as it was.
#[tokio::test]
async fn a_page_walks_the_table_it_was_opened_from() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 12).await?;
    let list = "%2Fadmin%2Fproducts%3Fsort%3D-name%26per_page%3D10";
    // By name down, ten a page: 12 to 3 on the first, 2 and 1 on the second.
    app.get("/admin/products/3")
        .acting_as(&admin)
        .header("Referer", "http://localhost/admin/products?sort=-name&per_page=10")
        .await
        .assert_ok()
        .assert_see("href=\"/admin/products?sort=-name&amp;per_page=10\"")
        .assert_see_in_order(&[
            &format!("href=\"/admin/products/4?back={list}\""),
            "data-keys=\"arrowleft\"",
            &format!("href=\"/admin/products/2?back={list}%26page%3D2\""),
            "data-keys=\"arrowright\"",
            "data-keys=\"e\"",
        ]);
    // Walking on, the address keeps the table, now at the page the record is on.
    app.get(format!("/admin/products/1?back={list}%26page%3D2"))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(&format!("href=\"/admin/products/2?back={list}%26page%3D2\""))
        .assert_see("aria-label=\"Next record\" type=\"button\" disabled");
    // Opened from anywhere else, it doesn't.
    app.get("/admin/products/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("Previous record");
    Ok(())
}

/// A resource or the panel may show a record's page as its edit form, every control disabled
/// and nothing to save; a resource without a form keeps its values.
#[tokio::test]
async fn a_page_may_show_the_form_disabled() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.view_style(ViewStyle::DisabledForm)).await?;
    products(&app, 1).await?;
    order(&app).await?;
    app.get("/admin/products/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<fieldset class=\"nv-form nv-form-disabled\" disabled>")
        .assert_see("value=\"Product 01\"")
        .assert_see("href=\"/admin/products/1/edit\"")
        .assert_see(">Cancel<")
        .assert_dont_see("Save changes")
        .assert_dont_see("<dt>Name</dt>");
    app.get("/admin/ledger/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<dt>Number</dt>")
        .assert_dont_see("nv-form-disabled");
    Ok(())
}

/// A page's values carry their notes, help, text around them, links, colours and label
/// places, and its sections fold and sit aside.
#[tokio::test]
async fn a_page_dresses_its_values() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    order(&app).await?;
    app.get("/admin/journal/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "<dt>Number<span class=\"nv-entry-hint\">Printed</span></dt>",
            "<dd data-color=\"success\">",
            "<span class=\"nv-entry-affix\">No.</span>",
            "data-tooltip=\"Order R-1\"",
            "href=\"https://shop.example.com/orders/R-1\" target=\"_blank\"",
            "R-1",
            "data-copy=\"R-1\"",
            "<span class=\"nv-entry-affix\">(paper)</span>",
            "<p class=\"nv-entry-helper\">As on the invoice.</p>",
            "<details class=\"nv-section is-aside\"",
            "Shipping",
            "data-label=\"inline\"",
            "Not yet",
            "data-label=\"hidden\"",
            "<dt class=\"nv-visually-hidden\">Is paid</dt>",
        ])
        .assert_dont_see("<details class=\"nv-section is-aside\" open>");
    Ok(())
}

/// An empty value shows its placeholder; the panel, a resource or a value may leave it out
/// instead, and a section whose values are all empty with it.
#[tokio::test]
async fn a_page_may_leave_out_empty_values() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    app.get("/admin/products/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "Notes",
            "<dt>Notes</dt>",
            "<span class=\"nv-cell-text is-placeholder\">—</span>",
        ]);
    order(&app).await?;
    app.get("/admin/tally/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<dt>Reference</dt>")
        .assert_dont_see("<dt>Ships at</dt>");
    let (app, admin, _) = app_with(sqlite(), |panel| panel.view_empty(Empty::Hide)).await?;
    products(&app, 1).await?;
    app.get("/admin/products/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<dt>In stock</dt>")
        .assert_dont_see("<dt>Notes</dt>")
        .assert_dont_see("is-placeholder");
    // A value with a placeholder of its own shows it.
    order(&app).await?;
    app.get("/admin/journal/1")
        .acting_as(&admin)
        .await
        .assert_see("Not yet");
    Ok(())
}

/// The panel's `view_in` opens every record's page in a dialog, unless a resource says, and a
/// resource that edits in a dialog shows its records in the same kind of window.
#[tokio::test]
async fn the_panel_says_where_pages_open() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.view_in(Place::Modal)).await?;
    products(&app, 1).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_see("hx-get=\"/admin/products/1\" hx-target=\"#nv-overlay\"");
    let drawer = |app: &Application, admin: &User| {
        app.get("/admin/catalog/1")
            .acting_as(admin)
            .header("HX-Request", "true")
            .header("HX-Target", "nv-overlay")
    };
    drawer(&app, &admin).await.assert_ok().assert_see("is-slide-over");
    let (app, admin, _) = support::app(sqlite()).await?;
    products(&app, 1).await?;
    app.get("/admin/catalog")
        .acting_as(&admin)
        .await
        .assert_see("hx-get=\"/admin/catalog/1\" hx-target=\"#nv-overlay\"");
    drawer(&app, &admin)
        .await
        .assert_ok()
        .assert_see("is-slide-over")
        .assert_see("nv-form-disabled");
    Ok(())
}

/// A page in a dialog leads to itself on a page of its own and, opened from the table, to the
/// records on either side of it there, in the same dialog.
#[tokio::test]
async fn a_dialog_leads_to_the_full_page_and_walks() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 3).await?;
    let list = "%2Fadmin%2Fcatalog%3Fsort%3Dname";
    app.get("/admin/catalog/2")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .header("HX-Current-URL", "http://localhost/admin/catalog?sort=name")
        .await
        .assert_ok()
        .assert_see("is-slide-over")
        .assert_see_in_order(&[
            &format!("href=\"/admin/catalog/1?back={list}\""),
            "data-keys=\"arrowleft\"",
            &format!("hx-get=\"/admin/catalog/1?back={list}\" hx-target=\"#nv-overlay\""),
            &format!("href=\"/admin/catalog/3?back={list}\""),
            "data-keys=\"arrowright\"",
            &format!("hx-get=\"/admin/catalog/3?back={list}\""),
            "aria-label=\"Open full page\"",
            &format!("href=\"/admin/catalog/2?back={list}\""),
        ]);
    // Opened from anywhere else, it leads only to its page.
    app.get("/admin/catalog/2")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .await
        .assert_ok()
        .assert_see("href=\"/admin/catalog/2\"")
        .assert_dont_see("Previous record");
    Ok(())
}

/// Deleted from its form reached from its own page, or from that page, a record leaves the user
/// at its table, as the page had it, never at its own page, which is gone.
#[tokio::test]
async fn a_record_deleted_from_its_page_goes_back_to_the_table() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 4).await?;
    let page = "/admin/products/1?back=%2Fadmin%2Fproducts%3Fpage%3D2";
    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .header("Referer", format!("http://localhost{page}"))
        .await
        .assert_ok()
        .assert_see(&format!("name=\"back\" value=\"{}\"", page.replace('&', "&amp;")));
    app.post("/admin/products/actions/delete")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", page), ("_confirmed", "1")])
        .await
        .assert_redirect_to("/admin/products?page=2");
    // From the page itself, which came back to itself after an action.
    app.post("/admin/products/actions/delete")
        .acting_as(&admin)
        .form([("records[]", "2"), ("back", "/admin/products/2"), ("_confirmed", "1")])
        .await
        .assert_redirect_to("/admin/products");
    // From its form's own page, with the script.
    app.post("/admin/products/actions/delete")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form([
            ("records[]", "3"),
            ("back", "/admin/products/3/edit"),
            ("_confirmed", "1"),
        ])
        .await
        .assert_header_contains("hx-location", "\"path\":\"/admin/products\"");
    app.assert_database_count("products", 1).await;
    Ok(())
}

/// A record's page reached again from itself, such as after one of its actions, still leads
/// back to the table it was opened from, not to itself.
#[tokio::test]
async fn a_page_reached_from_itself_leads_back_to_its_table() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 3).await?;
    app.get("/admin/products/2")
        .acting_as(&admin)
        .header("Referer", "http://localhost/admin/products/2")
        .await
        .assert_ok()
        .assert_dont_see("href=\"/admin/products/2\"")
        .assert_see("name=\"back\" value=\"/admin/products\"");
    app.get("/admin/products/2")
        .acting_as(&admin)
        .header(
            "Referer",
            "http://localhost/admin/products/2?back=%2Fadmin%2Fproducts%3Fsort%3Dname",
        )
        .await
        .assert_ok()
        .assert_see("href=\"/admin/products?sort=name\"")
        .assert_see("Previous record");
    Ok(())
}

/// An action that takes a record out of the user's sight leaves its page for the table; one
/// that doesn't comes back to the page.
#[tokio::test]
async fn an_action_that_hides_its_record_leaves_its_page() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 2).await?;
    app.post("/admin/shelf/actions/polish")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", "/admin/shelf/1")])
        .await
        .assert_redirect_to("/admin/shelf/1");
    app.post("/admin/shelf/actions/shelve")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", "/admin/shelf/1")])
        .await
        .assert_redirect_to("/admin/shelf");
    app.post("/admin/shelf/actions/shelve")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form([
            ("records[]", "2"),
            ("back", "/admin/shelf/2/edit?back=%2Fadmin%2Fshelf%3Fpage%3D1"),
        ])
        .await
        .assert_header_contains("hx-location", "\"path\":\"/admin/shelf?page=1\"");
    Ok(())
}

/// An action run from a record's page opened from the table comes back to the page still
/// walking that table.
#[tokio::test]
async fn an_action_keeps_the_table_its_page_walks() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 2).await?;
    let page = "/admin/shelf/1?back=%2Fadmin%2Fshelf%3Fsort%3Dname";
    app.get(page)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(&format!("name=\"back\" value=\"{page}\""));
    app.post("/admin/shelf/actions/polish")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", page)])
        .await
        .assert_redirect_to(page);
    Ok(())
}

/// A long title in a window's header keeps whole words and says itself in full on hover.
#[tokio::test]
async fn a_windows_title_is_whole_on_hover() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    app.get("/admin/catalog/1")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .await
        .assert_ok()
        .assert_see("title=\"Product 01\">Product 01</h2>");
    Ok(())
}

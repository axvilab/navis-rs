//! How the windows of an action, a form and a record look (`Window`), where an action's form
//! opens (`Action::open_in`), and what an action says of itself (`Action::description`).
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{
    Action, Actions, Color, Done, Form, Icon, Length, Place, RecordContext, RecordView, Resource, Width, Window,
};
use support::{Product, User, app, on_each_database, products};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Reprice {
    #[validate(min_value(1))]
    pub price_cents: i64,
}

fn reprice(name: &str) -> impl navis::RowAction<Product> {
    let action = Action::new(name)
        .color(Color::Danger)
        .description("The shop shows :title's new price at once.")
        .run(async |cx: RecordContext<User, Product>, reprice: Reprice| {
            let mut product = cx.into_record();
            product.update().price_cents(reprice.price_cents).await?;
            Ok(Done::notice("Repriced"))
        });
    match name {
        "drawer" => action.open_in(Place::Drawer),
        "page" => action.open_in(Place::Page).window(
            Window::new()
                .heading("Reprice :title")
                .icon(Icon::Tag)
                .width(Width::Narrow)
                .sticky_footer(),
        ),
        "wide" => action.window(Window::new().heading("Reprice :title").width(Width::Wide)),
        "exact" => action.window(
            Window::new()
                .description("In cents.")
                .width(Width::exact(Length::px(500))),
        ),
        _ => action,
    }
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.create_in(Place::Modal).window(
            Window::new()
                .heading("Product :title")
                .description("What the shop calls it.")
                .icon(Icon::Package)
                .sticky_footer(),
        )
    }

    fn view(view: RecordView<Product>) -> RecordView<Product> {
        view.open_in(Place::Drawer)
            .window(Window::new().heading("About :title").width(Width::Full))
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(reprice("plain"))
            .row(reprice("drawer"))
            .row(reprice("page"))
            .row(reprice("wide"))
            .row(reprice("exact"))
            .row(
                Action::new("hide")
                    .confirm("Hide :title?")
                    .description("The shop forgets :title until it is shown again.")
                    .run(async || Ok(Done::notice("Hidden"))),
            )
            .bulk(
                Action::new("reprice-all")
                    .run_many(async |_: Vec<Product>, _: Reprice| Ok(Done::notice("Repriced")))
                    .open_in(Place::Page)
                    .window(Window::new().heading("Reprice one product|Reprice :count :plural")),
            )
    }
}

/// The answer to a row action's button pressed with the script, for product 1.
async fn pressed(app: &Application, user: &User, action: &str) -> TestResponse {
    app.post(format!("/admin/products/actions/{action}"))
        .acting_as(user)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .form([("records[]", "1"), ("back", "/admin/products?page=1")])
        .await
}

async fn an_action_says_how_its_window_looks(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    // Nothing said: the dialog as ever, with what the action does under its heading.
    pressed(&app, &admin, "plain")
        .await
        .assert_ok()
        .assert_see("<dialog class=\"nv-modal\" id=\"nv-action-dialog\" data-modal data-width=\"lg\"")
        .assert_see("title=\"Plain\">Plain</h2>")
        .assert_see(">The shop shows Product 01&#039;s new price at once.</p>")
        .assert_see("<p class=\"nv-action-subject\">");
    pressed(&app, &admin, "drawer")
        .await
        .assert_see("<dialog class=\"nv-modal is-slide-over\" id=\"nv-action-dialog\" data-modal data-width=\"xl\"");
    // Its heading names the record, so the form doesn't again.
    pressed(&app, &admin, "wide")
        .await
        .assert_see("<dialog class=\"nv-modal is-sized\" id=\"nv-action-dialog\" data-modal data-width=\"3xl\"")
        .assert_see(">Reprice Product 01</h2>")
        .assert_dont_see("nv-action-subject");
    // The window says something itself: what the action does goes with the form.
    pressed(&app, &admin, "exact")
        .await
        .assert_see("style=\"--nv-modal-width: 500px\"")
        .assert_see("id=\"nv-action-dialog-description\">In cents.</p>")
        .assert_see("<p class=\"nv-action-explain\">The shop shows Product 01&#039;s new price at once.</p>");
    // An action that only asks says it under its question, in the panel's dialog and on the page.
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_see("data-confirm-description=\"The shop forgets Product 01 until it is shown again.\"");
    app.post("/admin/products/actions/hide")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_see("<p class=\"nv-action-explain\">The shop forgets Product 01 until it is shown again.</p>");
    Ok(())
}

async fn an_action_opens_on_a_page_of_its_own(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, customer) = app(connection).await?;
    products(&app, 2).await?;
    let address = "/admin/products/actions/page?records%5B%5D=1&back=%2Fadmin%2Fproducts%3Fpage%3D1";
    // The script goes to its address, so the back button and a reload work; so does a browser.
    pressed(&app, &admin, "page")
        .await
        .assert_header_contains("hx-location", &format!("\"path\":\"{address}\""))
        .assert_header_contains("hx-location", "\"target\":\"body\"");
    app.post("/admin/products/actions/page")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", "/admin/products?page=1")])
        .await
        .assert_redirect_to(address);
    // The button asks about changes not saved before it leaves them.
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_see("data-leaves");
    let page = app.get(address).acting_as(&admin).header("HX-Request", "true").await;
    page.assert_ok()
        .assert_see("<title>Page · Harbor Supplies</title>")
        .assert_see("<h1 class=\"nv-page-title\">Reprice Product 01</h1>")
        .assert_see("<p class=\"nv-page-subheading\">The shop shows Product 01&#039;s new price at once.</p>")
        .assert_see("<span class=\"nv-icon-tile\" data-color=\"danger\">")
        .assert_see("<div class=\"nv-action-page\" data-width=\"sm\">")
        .assert_see("nv-action-form is-footer-sticky")
        .assert_see("<input type=\"hidden\" name=\"back\" value=\"/admin/products?page=1\">")
        .assert_see("value=\"1099\"")
        .assert_dont_see("nv-action-dialog");
    // What is wrong comes back as the page, the script taking the form from it.
    app.post("/admin/products/actions/page")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-action-form")
        .form([
            ("records[]", "1"),
            ("_run", "1"),
            ("_page", "1"),
            ("price_cents", "0"),
            ("back", "/admin/products?page=1"),
        ])
        .await
        .assert_status(422)
        .assert_see("The Price cents field must be at least 1.")
        .assert_see("name=\"_page\"")
        .assert_see("data-unsaved-skip")
        .assert_dont_see("nv-action-dialog");
    // The address only shows: it runs nothing, whatever it carries, and asks who may.
    app.get(format!("{address}&_run=1&_confirmed=1&price_cents=5"))
        .acting_as(&admin)
        .await
        .assert_ok();
    app.assert_database_has("products", serde_json::json!({ "id": 1, "price_cents": 1099 }))
        .await;
    app.get(address).acting_as(&customer).await.assert_forbidden();
    app.get("/admin/products/actions/page?records%5B%5D=99")
        .acting_as(&admin)
        .await
        .assert_not_found();
    // An action without a form has no such page, and it never leads out of the panel.
    app.get("/admin/products/actions/hide?records%5B%5D=1")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.get("/admin/products/actions/page?records%5B%5D=1&back=https%3A%2F%2Fevil.example%2F")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("evil.example");
    // A bulk action's page names its records; too many for an address open in a dialog.
    app.get("/admin/products/bulk/reprice-all?records%5B%5D=1&records%5B%5D=2")
        .acting_as(&admin)
        .await
        .assert_see(">Reprice 2 products</h1>")
        .assert_dont_see("2 records selected");
    Ok(())
}

async fn too_many_records_for_an_address_open_in_a_dialog(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 300).await?;
    let keys: Vec<String> = (1..=300).map(|key: i64| key.to_string()).collect();
    let records: Vec<(&str, &str)> = keys.iter().map(|key| ("records[]", key.as_str())).collect();
    app.post("/admin/products/bulk/reprice-all")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .form(records)
        .await
        .assert_ok()
        .assert_header("HX-Retarget", "#nv-overlay")
        .assert_see(">Reprice 300 products</h2>");
    Ok(())
}

async fn a_form_and_a_record_say_how_their_windows_look(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.scope(async || {
        let mut product = Product::find_or_fail(1).await?;
        product.update().name("<b>Anchor</b> :label".to_owned()).await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    // A new record has no title yet: the form keeps its own heading.
    app.get("/admin/products/create")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .await
        .assert_ok()
        .assert_see("<dialog class=\"nv-modal is-above-keyboard\" id=\"nv-form-dialog\" data-modal data-width=\"2xl\"")
        .assert_see(">Product: new record</h2>")
        .assert_see("id=\"nv-form-dialog-description\">What the shop calls it.</p>");
    // The same on a page of its own; a record's text is never markup.
    let page = app.get("/admin/products/1/edit").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("<p class=\"nv-page-subheading\">What the shop calls it.</p>")
        .assert_see("class=\"nv-form is-footer-sticky\"")
        .assert_see("<span class=\"nv-icon-tile\" data-color=\"primary\">")
        .assert_see(">Product &lt;b&gt;Anchor&lt;/b&gt;");
    assert!(!page.text().contains("<b>Anchor"));
    let record = app
        .get("/admin/products/1")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .await;
    record.assert_ok()
        .assert_see(
            "<dialog class=\"nv-modal is-slide-over is-sized\" id=\"nv-record-dialog\" data-modal data-width=\"screen\"",
        )
        .assert_see(">About &lt;b&gt;Anchor&lt;/b&gt;");
    assert!(!record.text().contains("<b>Anchor"));
    app.get("/admin/products/1")
        .acting_as(&admin)
        .await
        .assert_see("<h1 class=\"nv-page-title\">About &lt;b&gt;Anchor&lt;/b&gt;");
    Ok(())
}

on_each_database! {
    an_action_says_how_its_window_looks => "windows_action",
    an_action_opens_on_a_page_of_its_own => "windows_page",
    too_many_records_for_an_address_open_in_a_dialog => "windows_many",
    a_form_and_a_record_say_how_their_windows_look => "windows_form",
}

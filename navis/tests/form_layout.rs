//! Long forms: tabs, steps, fieldsets and folding sections, in a resource's forms, an action's
//! form, a page's form and a record's page; and a step's "Next", which checks the fields so far
//! without saving.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use navis::{
    Action, Actions, Columns, Done, Form, Icon, InputForm, Page, PageContext, RecordContext, RecordView, Resource,
};
use serde_json::json;
use support::{Product, User, app, on_each_database, products, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required, max_length(40))]
    pub name: String,
    pub sku: String,
    #[validate(min_value(0))]
    pub price_cents: i64,
    #[validate(one_of(["active", "draft"]))]
    pub status: String,
    pub in_stock: bool,
    #[validate(max_length(10))]
    pub notes: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Restock {
    #[validate(min_value(1))]
    pub amount: i64,
    #[validate(required)]
    pub note: String,
}

/// A product created in two steps; an action asks in two steps too.
pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.step("Basics")
            .description("What it is.")
            .field(Product::name)
            .field(Product::sku)
            .field(Product::price_cents)
            .step("Stock")
            .icon(Icon::Package)
            .field(Product::status)
            .field(Product::in_stock)
            .field(Product::notes)
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.row(
            Action::new("Restock")
                .run(async |_: RecordContext<User, Product>, _restock: Restock| Ok(Done::notice("Restocked")))
                .form(|form| {
                    form.step("How many")
                        .field(Restock::amount)
                        .step("Why")
                        .field(Restock::note)
                }),
        )
    }
}

/// The same products in tabs, with a fieldset and a folded section.
pub struct TabbedProducts;

#[navis::resource(input = StoreProduct)]
impl Resource for TabbedProducts {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("tabbed-products");

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
            .tab("General")
            .icon(Icon::FileText)
            .field(Product::sku)
            .tab("Pricing")
            .field(Product::price_cents)
            .fieldset("Availability")
            .columns(Columns::Two)
            .field(Product::status)
            .field(Product::in_stock)
            .section("Notes")
            .collapsed()
            .field(Product::notes)
    }

    fn view(view: RecordView<Product>) -> RecordView<Product> {
        view.detail(Product::name)
            .tab("Stock")
            .detail(Product::status)
            .fieldset("Price")
            .detail(Product::price_cents)
            .tab("Code")
            .detail(Product::sku)
    }
}

/// The same products, the fields named out of the input struct's order; `in_stock` and `notes`
/// not named, so they follow `status`.
pub struct ReorderedProducts;

#[navis::resource(input = StoreProduct)]
impl Resource for ReorderedProducts {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("reordered-products");

    fn form(form: Form<Product>) -> Form<Product> {
        form.tab("Pricing")
            .field(Product::price_cents)
            .field(Product::status)
            .tab("General")
            .section("Code")
            .field(Product::sku)
            .field(Product::name)
    }
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Import {
    #[validate(required)]
    pub source: String,
    #[validate(required)]
    pub column: String,
}

/// A page's form in two steps.
#[navis::page(slug = "import")]
async fn import(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Import").add(
        InputForm::new()
            .run(run_import)
            .step("Source")
            .field(Import::source)
            .step("Columns")
            .field(Import::column)
            .submit_label("Import"),
    ))
}

/// A page's form naming its fields out of the input struct's order.
#[navis::page(slug = "reordered-import")]
async fn reordered_import(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Import").add(
        InputForm::new()
            .run(run_import)
            .section("Where")
            .field(Import::column)
            .section("What")
            .field(Import::source),
    ))
}

async fn run_import(_cx: PageContext<User>, _input: Import) -> navis::Result<Done> {
    Ok(Done::notice("Imported"))
}

/// Sent by the script, as a step's "Next" sends it from a page: a Precognition request for the
/// fields of the steps so far.
fn next(request: TestRequest, only: &str) -> TestRequest {
    request
        .header("hx-request", "true")
        .header("hx-target", "nv-page-form")
        .header("precognition", "true")
        .header("precognition-validate-only", only)
}

/// "Next" checks the fields of the steps up to its own, saves nothing, and says nothing of the
/// steps after it.
async fn next_checks_only_the_steps_so_far(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let basics = "name,sku,price_cents";
    let stock = "name,sku,price_cents,status,in_stock,notes";
    let sent = |name: &'static str, status: &'static str| {
        [
            ("name", name),
            ("sku", "R-1"),
            ("price_cents", "5"),
            ("status", status),
            ("in_stock", "0"),
        ]
    };
    next(app.post("/admin/products").acting_as(&admin), basics)
        .form(sent("", "sold"))
        .await
        .assert_unprocessable()
        .assert_json_path("errors", json!({ "name": ["The Name field is required."] }));
    next(app.post("/admin/products").acting_as(&admin), basics)
        .form(sent("Rope", "sold"))
        .await
        .assert_no_content()
        .assert_header("precognition-success", "true");
    next(app.post("/admin/products").acting_as(&admin), stock)
        .form(sent("Rope", "sold"))
        .await
        .assert_unprocessable()
        .assert_see("The selected Status is invalid.");
    next(app.post("/admin/products").acting_as(&admin), stock)
        .form(sent("Rope", "active"))
        .await
        .assert_no_content();
    app.assert_database_missing("products", json!({ "name": "Rope" })).await;
    // Without a list of fields every one is checked, as the framework does.
    app.post("/admin/products")
        .acting_as(&admin)
        .header("precognition", "true")
        .form(sent("", "sold"))
        .await
        .assert_unprocessable()
        .assert_see("The Name field is required.")
        .assert_see("The selected Status is invalid.");

    // The whole form saves as any other.
    app.post("/admin/products")
        .acting_as(&admin)
        .form([
            ("name", "Rope"),
            ("sku", "R-1"),
            ("price_cents", "5"),
            ("status", "active"),
            ("in_stock", "0"),
        ])
        .await
        .assert_redirect_to("/admin/products");
    app.assert_database_has("products", json!({ "name": "Rope" })).await;
    Ok(())
}

/// The form for a new record shows its steps in order, each with its fields, numbered for a
/// page without the script; the form for a record shows them as tabs, and a record's page
/// draws them so too.
async fn steps_show_in_order_and_as_tabs_on_edit(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-form-steps")
        .assert_see("Steps of the form")
        .assert_see_in_order(&[
            "nv-form-step-number\">1.</span><span>Basics",
            "What it is.",
            "name=\"name\"",
            "name=\"price_cents\"",
            "data-step-next",
            "nv-form-step-number\">2.</span><span>Stock",
            "name=\"status\"",
            "data-step-back",
        ])
        .assert_dont_see("data-form-tabs");
    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-form-tabs")
        .assert_see_in_order(&["data-form-tab", "Basics", "data-form-tab", "Stock"])
        .assert_see("id=\"nv-part-name\" ")
        .assert_dont_see("data-form-steps")
        .assert_dont_see("data-step-next");
    Ok(())
}

/// A form sent with errors opens on the first step or tab with one, which counts them; a
/// folded section with one opens.
async fn the_part_with_an_error_opens(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let refused = app
        .post("/admin/products")
        .acting_as(&admin)
        .from("/admin/products/create")
        .form([
            ("name", "Rope"),
            ("sku", "R-1"),
            ("price_cents", "5"),
            ("status", "sold"),
            ("in_stock", "0"),
        ])
        .await;
    refused.assert_redirect_back_with_errors(&["status"]);
    app.get("/admin/products/create")
        .acting_as(&admin)
        .with_cookies_from(&refused)
        .await
        .assert_ok()
        .assert_see("<section class=\"nv-form-step\" ")
        .assert_see("<section class=\"nv-form-step is-active\" aria-labelledby=\"nv-step-status\"")
        .assert_see("One error");

    // Tabs: the tab sent back stays open, unless another has an error.
    let kept = app
        .post("/admin/tabbed-products")
        .acting_as(&admin)
        .from("/admin/tabbed-products/create")
        .form([
            ("_tab", "nv-part-price_cents"),
            ("name", ""),
            ("sku", "R-1"),
            ("price_cents", "5"),
            ("status", "active"),
            ("in_stock", "0"),
        ])
        .await;
    app.get("/admin/tabbed-products/create")
        .acting_as(&admin)
        .with_cookies_from(&kept)
        .await
        .assert_see("name=\"_tab\" value=\"nv-part-price_cents\"")
        .assert_see("class=\"nv-form-part is-active\" role=\"tabpanel\" id=\"nv-part-price_cents\"");
    let failed = app
        .post("/admin/tabbed-products")
        .acting_as(&admin)
        .from("/admin/tabbed-products/create")
        .form([
            ("_tab", "nv-part-sku"),
            ("name", "Rope"),
            ("sku", "R-1"),
            ("notes", "Far too long for it"),
            ("price_cents", "5"),
            ("status", "active"),
            ("in_stock", "0"),
        ])
        .await;
    app.get("/admin/tabbed-products/create")
        .acting_as(&admin)
        .with_cookies_from(&failed)
        .await
        .assert_see("name=\"_tab\" value=\"nv-part-price_cents\"")
        .assert_see("class=\"nv-form-part is-active\" role=\"tabpanel\" id=\"nv-part-price_cents\"")
        .assert_see("data-color=\"danger\" data-size=\"xs\" data-tooltip=\"One error\"")
        // Folded, but open with its error.
        .assert_see("<details class=\"nv-section\" open>");
    Ok(())
}

/// Tabs, a fieldset and a folded section, on the form and on the record's page.
async fn tabs_and_fieldsets_draw_in_place(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.get("/admin/tabbed-products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "name=\"name\"",
            "role=\"tablist\" aria-label=\"Parts of the form\"",
            "href=\"#nv-part-sku\"",
            "General",
            "href=\"#nv-part-price_cents\"",
            "Pricing",
            "id=\"nv-part-sku\"",
            "name=\"sku\"",
            "id=\"nv-part-price_cents\"",
            "<fieldset class=\"nv-fieldset\">",
            "Availability",
            "data-columns=\"2\"",
            "name=\"status\"",
            "<details class=\"nv-section\">",
            "Notes",
        ]);
    app.get("/admin/tabbed-products/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "role=\"tablist\" aria-label=\"Parts of the page\"",
            "Stock",
            "Code",
            "<fieldset class=\"nv-fieldset\">",
            "Price",
        ])
        .assert_dont_see("name=\"_tab\"");
    Ok(())
}

/// A form draws its fields in the order it names them, so a tab or a section holds the fields
/// named after it; a field it doesn't name follows the field before it in the input struct.
#[tokio::test]
async fn fields_draw_in_the_order_named() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/reordered-products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "href=\"#nv-part-price_cents\"",
            "Pricing",
            "href=\"#nv-part-sku\"",
            "General",
            "id=\"nv-part-price_cents\"",
            "name=\"price_cents\"",
            "name=\"status\"",
            "name=\"in_stock\"",
            "name=\"notes\"",
            "id=\"nv-part-sku\"",
            "Code",
            "name=\"sku\"",
            "name=\"name\"",
        ]);
    app.get("/admin/reordered-import")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["Where", "name=\"column\"", "What", "name=\"source\""]);
    Ok(())
}

/// An action's form in steps: "Next" checks the first without running it.
async fn an_actions_steps_check_before_it_runs(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    let check = |amount: &'static str| {
        app.post("/admin/products/actions/restock")
            .acting_as(&admin)
            .header("HX-Request", "true")
            .header("HX-Target", "nv-action-form")
            .header("Precognition", "true")
            .header("Precognition-Validate-Only", "amount")
            .form([("records[]", "1"), ("_run", "1"), ("amount", amount)])
    };
    check("0")
        .await
        .assert_unprocessable()
        .assert_json_path("errors", json!({ "amount": ["The Amount field must be at least 1."] }));
    check("3").await.assert_no_content();
    Ok(())
}

/// A page's form in steps: "Next" checks the first without running its handler.
#[tokio::test]
async fn a_page_forms_steps_check_before_it_runs() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/import")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "Source",
            "name=\"source\"",
            "data-step-next",
            "Columns",
            "name=\"column\"",
        ]);
    let refused = next(app.post("/admin/import").acting_as(&admin), "source")
        .from("/admin/import")
        .form([("_form", "run_import"), ("source", ""), ("column", "")])
        .await;
    refused
        .assert_unprocessable()
        .assert_json_path("errors", json!({ "source": ["The Source field is required."] }));
    next(app.post("/admin/import").acting_as(&admin), "source")
        .form([("_form", "run_import"), ("source", "shop.csv"), ("column", "")])
        .await
        .assert_no_content();
    Ok(())
}

on_each_database! {
    next_checks_only_the_steps_so_far => "navis_layout_1",
    steps_show_in_order_and_as_tabs_on_edit => "navis_layout_2",
    the_part_with_an_error_opens => "navis_layout_3",
    tabs_and_fieldsets_draw_in_place => "navis_layout_4",
    an_actions_steps_check_before_it_runs => "navis_layout_5",
}

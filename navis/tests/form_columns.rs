//! Form columns, in layers: the panel's, a form's, a section's, and how many a field spans.

mod support;

use laravel::testing::prelude::*;
use navis::block::{Callout, Text};
use navis::{Action, Actions, Columns, Done, Form, Place, Resource};
use support::{Order, Product, app, app_with, products, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
    pub notes: Option<String>,
}

/// What restocking asks.
#[laravel::input]
#[validate(anyone)]
pub struct Restock {
    pub quantity: i64,
    pub note: Option<String>,
}

/// A form of three columns whose second section has four, and a field over two of them.
pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.columns(Columns::Three)
            .field(Product::name)
            .span(Columns::Two)
            .section("Stock")
            .columns(Columns::Four)
            .block(Callout::new("Prices include tax"))
            .field(Product::price_cents)
            .section("Notes")
            .field(Product::notes)
            .wide()
            .block(Text::new("Saved for the whole team"))
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.row(
            Action::new("Restock")
                .input::<Restock>()
                .form(|form| form.columns(Columns::One))
                .run(async |_product: Product, _restock: Restock| Ok(Done::notice("Restocked"))),
        )
    }
}

#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct StoreOrder {
    #[validate(required)]
    pub reference: String,
    pub is_paid: bool,
}

/// A form that says nothing of columns: the panel's. It opens in a dialog.
pub struct Orders;

#[navis::resource(input = StoreOrder)]
impl Resource for Orders {
    type Model = Order;

    fn form(form: Form<Order>) -> Form<Order> {
        form.create_in(Place::Modal)
    }
}

/// The nearest layer wins: the section's, else the form's, else the panel's.
#[tokio::test]
async fn the_nearest_layer_sets_the_columns() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "<div class=\"nv-form-grid\" data-columns=\"3\">",
            "<div class=\"nv-form-item\" data-span=\"2\">",
            "name=\"name\"",
            "Stock",
            "<div class=\"nv-form-grid\" data-columns=\"4\">",
            "name=\"price_cents\"",
            "Notes",
            "<div class=\"nv-form-grid\" data-columns=\"3\">",
            "<div class=\"nv-form-item\" data-span=\"full\">",
            "name=\"notes\"",
        ]);
    // The panel's two, when neither the form nor a section says.
    app.get("/admin/orders/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<div class=\"nv-form-grid\" data-columns=\"2\">");
    Ok(())
}

/// The panel's columns apply to every form that says nothing, in a dialog too; an action's
/// form has its own.
#[tokio::test]
async fn the_panel_sets_the_columns_of_every_form() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.form_columns(Columns::One)).await?;
    products(&app, 1).await?;
    app.get("/admin/orders/create")
        .acting_as(&admin)
        .await
        .assert_see("<div class=\"nv-form-grid\" data-columns=\"1\">");
    app.get("/admin/orders/create")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .await
        .assert_see("id=\"nv-form-dialog\"")
        .assert_see("<div class=\"nv-form-grid\" data-columns=\"1\">");
    app.post("/admin/products/actions/restock")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_ok()
        .assert_see("<div class=\"nv-form-grid\" data-columns=\"1\">");
    // A narrow form, on a narrow window or in a dialog, is one column.
    let css = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/public/css/navis.css"))?;
    assert!(css.contains(".nv-form-grid[data-columns=\"3\"] { --nv-form-columns: 3; }"));
    assert!(
        css.contains("@container (max-width: 30rem) {\n  .nv-form-grid { grid-template-columns: minmax(0, 1fr); }")
    );
    Ok(())
}

/// A dialog is wide enough to keep three or four columns side by side; two fit the usual one.
#[tokio::test]
async fn a_dialog_widens_for_three_columns() -> laravel::Result<()> {
    let dialog = async |columns: Columns| -> laravel::Result<String> {
        let (app, admin, _) = app_with(sqlite(), move |panel| panel.form_columns(columns)).await?;
        let page = app
            .get("/admin/orders/create")
            .acting_as(&admin)
            .header("HX-Request", "true")
            .header("HX-Target", "nv-overlay")
            .await;
        Ok(page.text())
    };
    assert!(
        dialog(Columns::Two)
            .await?
            .contains("id=\"nv-form-dialog\" data-modal data-width=\"2xl\"")
    );
    assert!(
        dialog(Columns::Three)
            .await?
            .contains("id=\"nv-form-dialog\" data-modal data-width=\"4xl\"")
    );
    Ok(())
}

/// A block among the fields sits where the form names it, the whole row wide.
#[tokio::test]
async fn a_block_sits_among_the_fields() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "name=\"name\"",
            "Stock",
            "data-span=\"full\"",
            "Prices include tax",
            "name=\"price_cents\"",
            "name=\"notes\"",
            "Saved for the whole team",
            "nv-form-actions",
        ]);
    Ok(())
}

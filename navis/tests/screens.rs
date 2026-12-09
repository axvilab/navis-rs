mod support;

use laravel::testing::prelude::*;
use navis::block::{Button, Callout, Stat, Text};
use navis::{Resource, Screens, Width};
use support::{Product, User, app, products, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
}

pub struct Products;

/// Blocks of its own on each of its screens: fixed ones and ones worked out on each visit,
/// from the database, the record and the user.
#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn screens(screens: Screens<Product>) -> Screens<Product> {
        screens
            .list(|list| {
                list.header(Button::link("Import", "/admin/imports"))
                    .above_using(async |cx| {
                        let count = Product::query().count().await?;
                        Ok(vec![Stat::new(cx.text("In the shop"), count).into()])
                    })
                    .below(Text::new("Prices include tax."))
            })
            .create(|create| create.above(Callout::new("New products start as drafts")))
            .edit(|edit| {
                edit.below_using(async |cx| {
                    let name = cx.record().map(|product| product.name.clone()).unwrap_or_default();
                    Ok(vec![Text::new(format!("Editing {name}")).into()])
                })
            })
            .record(|record| {
                record.aside_width(Width::Medium).aside_using(async |cx| {
                    let by = cx.user::<User>().map(|user| user.name.clone()).unwrap_or_default();
                    let sku = cx.record().map(|product| product.sku.clone()).unwrap_or_default();
                    Ok(vec![Callout::new(format!("{sku}, seen by {by}")).into()])
                })
            })
    }
}

#[tokio::test]
async fn a_resource_puts_blocks_of_its_own_on_its_screens() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 2).await?;

    let list = app.get("/admin/products").acting_as(&admin).await;
    list.assert_ok()
        .assert_see("href=\"/admin/imports\"")
        .assert_see_in_order(&[
            "nv-screen-above",
            "In the shop",
            "<div class=\"nv-stat-value\">2</div>",
            "<table",
            "nv-screen-below",
            "Prices include tax.",
        ]);

    app.get("/admin/products/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["New products start as drafts", "<form"]);

    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Editing Product 01");

    app.get("/admin/products/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("style=\"--nv-aside-width: 28rem\"")
        .assert_see("SKU-001, seen by Demo Admin");
    Ok(())
}

#[tokio::test]
async fn a_dialog_shows_the_screen_without_the_resources_blocks() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    let dialog = app
        .get("/admin/products/1/edit")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .await;
    dialog.assert_ok().assert_dont_see("Editing Product 01");
    Ok(())
}

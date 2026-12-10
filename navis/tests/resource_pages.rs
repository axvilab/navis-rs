//! Pages an application writes for a resource and for one of its records.

mod support;

use laravel::testing::prelude::*;
use navis::block::{Detail, Text};
use navis::{Page, PageContext, RecordContext, Resource};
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

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn title(product: &Product) -> String {
        product.name.clone()
    }
}

/// A page of the resource, at `/admin/products/import`.
#[navis::page(resource = Products, slug = "import", label = "Import")]
async fn import(cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Import products")).add(Text::new("Drop a CSV here")))
}

/// A page of one product, at `/admin/products/{id}/stock`, for products in stock only.
#[navis::page(resource = Products, slug = "stock", label = "Stock", allowed = in_stock)]
async fn stock(cx: RecordContext<User, Product>) -> navis::Result<Page> {
    let product = cx.record();
    Ok(Page::new(format!("Stock of {}", product.name)).add(Detail::new("SKU", product.sku.clone())))
}

fn in_stock(_user: &User, product: &Product) -> bool {
    product.in_stock
}

#[tokio::test]
async fn a_resource_has_pages_of_its_own() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/products/import")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Import products")
        .assert_see("Drop a CSV here")
        .assert_see_in_order(&["nv-breadcrumbs", "Products", "Import products"]);
    Ok(())
}

#[tokio::test]
async fn a_record_has_pages_of_its_own_behind_its_tabs() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 2).await?;

    // Product 2 is in stock: its page shows the record, under its breadcrumbs and tabs.
    app.get("/admin/products/2/stock")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Stock of Product 02")
        .assert_see("SKU-002")
        .assert_see_in_order(&["nv-breadcrumbs", "Products", "Product 02", "Stock of Product 02"])
        .assert_see_in_order(&[
            "nv-record-tabs",
            "/admin/products/2\"",
            "Overview",
            "/admin/products/2/stock",
        ])
        .assert_see("aria-current=\"page\"");

    // The record's own page leads there too; its form, a mode of the record, has no tabs.
    app.get("/admin/products/2")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["nv-record-tabs", "/admin/products/2/stock"]);
    app.get("/admin/products/2/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("nv-record-tabs");

    // Product 1 isn't in stock: its page is refused, and its tabs leave it out.
    app.get("/admin/products/1/stock")
        .acting_as(&admin)
        .await
        .assert_forbidden();
    app.get("/admin/products/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("/admin/products/1/stock");

    // No such record, no such page.
    app.get("/admin/products/99/stock")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.get("/admin/products/2/nothing")
        .acting_as(&admin)
        .await
        .assert_not_found();
    Ok(())
}

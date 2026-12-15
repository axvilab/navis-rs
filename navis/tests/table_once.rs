//! A resource's `table` runs once as the panel starts: its record's page reads its values with the
//! same table. In a binary of its own, which starts one panel.
mod support;

use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::testing::prelude::*;
use navis::{RecordView, Resource, Table};
use support::{Product, products, sqlite};

static RUNS: AtomicUsize = AtomicUsize::new(0);

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        RUNS.fetch_add(1, Ordering::Relaxed);
        table
            .column(Product::name)
            .column(Product::sku)
            .tooltip(|product: &Product| format!("Code of {}", product.name))
    }

    fn view(view: RecordView<Product>) -> RecordView<Product> {
        view.detail(Product::sku).detail(Product::status)
    }
}

#[tokio::test]
async fn a_resources_table_is_built_once() -> laravel::Result<()> {
    let (app, admin, _) = support::app(sqlite()).await?;
    assert_eq!(RUNS.load(Ordering::Relaxed), 1);
    products(&app, 1).await?;
    // The list keeps its own columns, and the page has its value dressed as the table's.
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["data-col=\"name\"", "data-col=\"sku\""])
        .assert_dont_see("data-col=\"status\"");
    app.get("/admin/products/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-tooltip=\"Code of Product 01\"");
    Ok(())
}

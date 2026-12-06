mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::prelude::*;
use navis::{Currency, Icon, Resource, Table};
use support::{Product, app, on_each_database, products};

/// A table whose cells say more than their values.
pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
    const ICON: Icon = Icon::Package;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .description(|product: &Product| format!("Code {}", product.sku))
            .tooltip(|product: &Product| format!("About {}", product.name))
            .url(|product: &Product| format!("https://shop.example/{}", product.sku))
            .open_in_new_tab()
            .column(Product::status)
            .badge()
            .icon_for("draft", Icon::Pencil)
            .column(Product::sku)
            .icon(Icon::Barcode)
            .computed("doubled", |product: &Product| product.price_cents * 2)
            .label("Twice the price")
            .money_minor(Currency::USD)
            .computed("note", |product: &Product| product.notes.clone())
            .placeholder("No note")
            .row_url(|product: &Product| format!("/shop/{}", product.sku))
    }
}

async fn cells_carry_descriptions_links_tooltips_and_icons(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 3).await?;
    let page = app.get("/admin/products").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("data-tooltip=\"About Product 01\"")
        .assert_see(
            "<a class=\"nv-cell-link\" href=\"https://shop.example/SKU-001\" target=\"_blank\" rel=\"noopener noreferrer\">",
        )
        .assert_see("<span class=\"nv-cell-description\">Code SKU-001</span>")
        // The draft's badge has its icon; the others none.
        .assert_see_in_order(&["Product 03", "<span class=\"nv-badge\" data-color=\"gray\"><svg", "Draft"])
        .assert_see("<span class=\"nv-cell-text-icon\"><svg");
    Ok(())
}

async fn computed_columns_show_what_the_row_works_out(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Twice the price")
        // 1099 cents twice, as money, at the end of the cell like other money.
        .assert_see_in_order(&["data-col=\"doubled\" data-align=\"end\"", "$21.98"])
        .assert_see_in_order(&["data-col=\"note\"", "No note"])
        // Neither sorted nor searched: no link to sort by them.
        .assert_dont_see("sort=doubled");
    // Asking to sort by one changes nothing.
    app.get("/admin/products?sort=doubled")
        .acting_as(&admin)
        .await
        .assert_ok();
    Ok(())
}

async fn a_row_leads_where_the_table_sends_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-row-click")
        .assert_see("<a href=\"/shop/SKU-001\" hx-boost=\"false\" data-row-link hidden");
    Ok(())
}

on_each_database! {
    cells_carry_descriptions_links_tooltips_and_icons => "navis_cells_1",
    computed_columns_show_what_the_row_works_out => "navis_cells_2",
    a_row_leads_where_the_table_sends_it => "navis_cells_3",
}

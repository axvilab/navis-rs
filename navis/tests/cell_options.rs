mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::prelude::*;
use navis::{Currency, Icon, Length, Resource, Screen, Table, Width};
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
            .visible_from(Screen::Laptop)
            .computed("doubled", |product: &Product| product.price_cents * 2)
            .label("Twice the price, in dollars")
            .money_minor(Currency::USD)
            .computed("note", |product: &Product| product.notes.clone())
            .placeholder("No note")
            .wrap(true)
            .column(Product::created_at)
            .with_seconds()
            .width(Width::exact(Length::rem(12.0)))
            .min_width(Length::rem(10.0))
            .column(Product::updated_at)
            .label("Last changed on")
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
        // A long heading carries its whole text, for when its column cuts it short.
        .assert_see(
            "<span class=\"nv-heading-text\" title=\"Twice the price, in dollars\">Twice the price, in dollars</span>",
        )
        .assert_see("<span class=\"nv-heading-text\">Name</span>")
        // Over a date, a heading is cut short sooner, so it carries its whole text sooner too.
        .assert_see("<span class=\"nv-heading-text\" title=\"Last changed on\">Last changed on</span>")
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

async fn moments_show_seconds_only_when_asked(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.travel_to("2026-12-03T22:41:07Z".parse::<laravel::time::Timestamp>()?);
    products(&app, 1).await?;
    let page = app.get("/admin/products").acting_as(&admin).await;
    page.assert_ok();
    let text = page.text();
    let cell = |name: &str| {
        let start = text.find(&format!("<td data-col=\"{name}\"")).expect("the cell");
        text[start..start + text[start..].find("</td>").expect("its end")].to_owned()
    };
    assert!(cell("created_at").contains("12:41:07"), "{}", cell("created_at"));
    let updated = cell("updated_at");
    assert!(
        updated.contains("Dec 4, 2026, 12:41") && !updated.contains(":07"),
        "{updated}"
    );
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

async fn a_column_can_wait_for_a_wider_window(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        // Its heading and its cells alike, so the stylesheet hides both on a narrower window.
        .assert_see("<th scope=\"col\" data-col=\"sku\" data-align=\"start\" data-visible-from=\"lg\">")
        .assert_see("<td data-col=\"sku\" data-align=\"start\" data-label=\"Sku\" data-visible-from=\"lg\">")
        .assert_dont_see("data-col=\"name\" data-align=\"start\" data-visible-from");
    Ok(())
}

async fn columns_take_the_width_they_are_given(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    let page = app.get("/admin/products").acting_as(&admin).await;
    page.assert_ok()
        // A width in rem is the heading's width and its cells' widest value.
        .assert_see(
            "data-col=\"created_at\" data-align=\"start\" style=\"--nv-col-width: 12rem; --nv-col-min: 10rem; --nv-col-max: 12rem\"",
        )
        .assert_see("data-label=\"Created at\" style=\"--nv-col-cap: 12rem\"")
        // A column that wraps says so on its heading and its cells.
        .assert_see("data-col=\"note\" data-align=\"start\" data-wrap>")
        // A badge keeps to its values' width; text takes the room to spare.
        .assert_see("data-col=\"status\" data-align=\"start\" data-shrink>")
        .assert_dont_see("data-col=\"name\" data-align=\"start\" data-shrink");
    Ok(())
}

on_each_database! {
    columns_take_the_width_they_are_given => "navis_cells_6",
    a_column_can_wait_for_a_wider_window => "navis_cells_5",
    cells_carry_descriptions_links_tooltips_and_icons => "navis_cells_1",
    computed_columns_show_what_the_row_works_out => "navis_cells_2",
    a_row_leads_where_the_table_sends_it => "navis_cells_3",
    moments_show_seconds_only_when_asked => "navis_cells_4",
}

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::prelude::*;
use navis::{Currency, Icon, Resource, Table};
use support::{Product, app, on_each_database, products, sqlite};

/// A table filtered by its columns' types.
pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
    const ICON: Icon = Icon::Package;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .sortable()
            .column(Product::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .column(Product::status)
            .filter(Product::status)
            .filter(Product::in_stock)
            .filter(Product::price_cents)
            .filter(Product::released_on)
            .filter(Product::sku)
            .default_sort(Product::name, navis::Direction::Ascending)
    }
}

// The seeded products: 01 to 06, priced 10.99 to 60.99; every third a draft; even ones in
// stock; every fourth not released, the rest on 2026-01-05.

async fn every_filter_waits_in_the_menu_until_set(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("id=\"nv-filter-menu\"")
        .assert_see_in_order(&[
            "data-filter-open=\"status\"",
            "data-filter-open=\"in_stock\"",
            "data-filter-open=\"price_cents\"",
        ])
        .assert_dont_see("class=\"nv-filter is-active\"")
        // Each form folds out under the filter's name, which closes it again without the
        // script; the way back to the list is the script's and isn't drawn without it.
        .assert_see_in_order(&[
            "<summary class=\"nv-filter-item\" data-filter-open=\"status\">",
            "<button type=\"button\" class=\"nv-filter-back\" data-filter-back",
        ]);
    let css = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/public/css/navis.css"))?;
    assert!(css.contains(":root:not([data-script]) .nv-filter-back,"));
    Ok(())
}

async fn filters_narrow_the_rows(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 6).await?;
    let names = |page: &laravel::testing::TestResponse| -> Vec<String> {
        (1..=6)
            .map(|number| format!("Product {number:02}"))
            .filter(|name| page.text().contains(name.as_str()))
            .collect()
    };
    let draft = app.get("/admin/products?status=draft").acting_as(&admin).await;
    draft.assert_ok();
    assert_eq!(names(&draft), ["Product 03", "Product 06"]);

    let stocked = app.get("/admin/products?in_stock=yes").acting_as(&admin).await;
    assert_eq!(names(&stocked), ["Product 02", "Product 04", "Product 06"]);

    // In whole dollars, though the column keeps cents.
    let priced = app.get("/admin/products?price_cents=20..40").acting_as(&admin).await;
    // A range of money's boxes say the currency's code.
    priced.assert_see_in_order(&[
        "<span class=\"nv-affix is-prefix\"><span>USD</span></span>",
        "name=\"price_cents:from\"",
        "<span class=\"nv-affix is-prefix\"><span>USD</span></span>",
        "name=\"price_cents:to\"",
    ]);
    assert_eq!(names(&priced), ["Product 02", "Product 03"]);
    // Exactly at the ends: 20.99 and 30.99 are Product 02 and 03, whatever floats would say.
    for range in ["20.99..30.99", "20,99..30,99", "20.990..30.99"] {
        let exact = app
            .get(format!("/admin/products?price_cents={range}"))
            .acting_as(&admin)
            .await;
        assert_eq!(names(&exact), ["Product 02", "Product 03"], "{range}");
    }
    let past = app
        .get("/admin/products?price_cents=20.991..30.989")
        .acting_as(&admin)
        .await;
    assert!(names(&past).is_empty(), "{:?}", names(&past));

    let released = app
        .get("/admin/products?released_on=2026-01-01..2026-01-31")
        .acting_as(&admin)
        .await;
    assert_eq!(
        names(&released),
        ["Product 01", "Product 02", "Product 03", "Product 05", "Product 06"]
    );

    let worded = app.get("/admin/products?sku=005").acting_as(&admin).await;
    assert_eq!(names(&worded), ["Product 05"]);

    let together = app
        .get("/admin/products?status=active&in_stock=no")
        .acting_as(&admin)
        .await;
    assert_eq!(names(&together), ["Product 01", "Product 05"]);
    Ok(())
}

async fn a_set_filter_is_a_chip_and_stays_in_every_address(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 3).await?;
    app.get("/admin/products?in_stock=1&price_cents%3Afrom=20&sort=name")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("class=\"nv-filter is-active\"")
        .assert_see("<span class=\"nv-filter-value\">Yes</span>")
        .assert_see("<span class=\"nv-filter-value\">From $20.00</span>")
        // Sorting keeps the filters, written as the table writes them.
        .assert_see_html("?in_stock=yes&amp;price_cents=20..&amp;sort=-name\"")
        // A chip clears its own filter only.
        .assert_see("href=\"/admin/products?price_cents=20..&amp;sort=name\"");
    Ok(())
}

async fn what_no_filter_understands_is_ignored(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    app.get("/admin/products?in_stock=maybe&price_cents=x..y&released_on=soon&color=red")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Product 01")
        .assert_see("Product 02")
        .assert_dont_see("class=\"nv-filter is-active\"");
    Ok(())
}

async fn nothing_left_says_so_with_a_way_back(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    app.get("/admin/products?price_cents=1000..")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Nothing matches these filters")
        .assert_see("<span class=\"nv-btn-label\">Clear filters</span>")
        .assert_dont_see("<span class=\"nv-btn-label\">Clear search</span>");
    // A search and filters that find nothing together: the words name both, and each button
    // clears one of them, keeping the other.
    app.get("/admin/products?search=Product&price_cents=1000..")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Nothing matches “Product” with these filters")
        .assert_see("Try other words or values, or clear the search or the filters.")
        .assert_see_in_order(&[
            "class=\"nv-table-empty\"",
            "href=\"/admin/products?price_cents=1000..\"",
            "Clear search",
            "href=\"/admin/products?search=Product\"",
            "Clear filters",
        ]);
    Ok(())
}

async fn a_swap_puts_the_tables_own_address_in_the_bar(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/products?released_on%3Afrom=2026-01-01")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await
        .assert_ok()
        .assert_header("HX-Push-Url", "/admin/products?released_on=2026-01-01..");
    Ok(())
}

on_each_database! {
    every_filter_waits_in_the_menu_until_set => "navis_filters_1",
    filters_narrow_the_rows => "navis_filters_2",
    a_set_filter_is_a_chip_and_stays_in_every_address => "navis_filters_3",
    what_no_filter_understands_is_ignored => "navis_filters_4",
    nothing_left_says_so_with_a_way_back => "navis_filters_5",
    a_swap_puts_the_tables_own_address_in_the_bar => "navis_filters_6",
}

/// The filter menu and a set filter's chip are `<details>`: they open without the script, and a
/// filter not yet set folds its form out under its name.
#[tokio::test]
async fn the_filter_menus_open_without_the_script() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/products?in_stock=1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<details class=\"nv-dd\" data-dropdown data-placement=\"bottom-end\" id=\"nv-filter-menu\">")
        .assert_see("<summary class=\"nv-btn is-square nv-dd-trigger\" data-variant=\"outlined\" data-color=\"gray\" aria-label=\"Filters\" data-dropdown-trigger")
        .assert_see_in_order(&[
            "<details class=\"nv-filter-entry\" data-filter-entry=\"status\">",
            "<summary class=\"nv-filter-item\" data-filter-open=\"status\">",
            "<div class=\"nv-filter-pane\" data-filter-pane=\"status\">",
            "<form class=\"nv-filter-form\" id=\"nv-filter-form-status\"",
            "</details>",
        ])
        .assert_see("<details class=\"nv-dd\" data-dropdown data-placement=\"bottom-start\" id=\"nv-filter-in_stock\" data-filter-chip=\"in_stock\">")
        .assert_see("<summary class=\"nv-filter-chip nv-dd-trigger\" data-dropdown-trigger>")
        .assert_dont_see("data-dropdown-panel role=\"dialog\" aria-label=\"In stock\" tabindex=\"-1\" hidden");
    Ok(())
}

/// Without the script a set filter's entry in the menu folds out its form as one not set does:
/// prefilled, with a way to clear it, and with ids of its own beside its chip's form.
#[tokio::test]
async fn a_set_filter_folds_out_in_the_menu_without_the_script() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin/products?in_stock=1").acting_as(&admin).await;
    page.assert_ok().assert_see_in_order(&[
        "id=\"nv-filter-menu\"",
        "<details class=\"nv-filter-entry\" data-filter-entry=\"in_stock\">",
        "<summary class=\"nv-filter-item\" data-filter-open=\"in_stock\">",
        "<span class=\"nv-filter-item-value\">Yes</span>",
        "<div class=\"nv-filter-pane\" data-filter-pane=\"in_stock\">",
        "<form class=\"nv-filter-form\" id=\"nv-filter-menu-form-in_stock\"",
        "<span>Clear</span>",
        "id=\"nv-filter-menu-in_stock-yes\"",
        "</details>",
    ]);
    let html = page.text();
    let radio = html
        .split("id=\"nv-filter-menu-in_stock-yes\"")
        .nth(1)
        .and_then(|rest| rest.split('>').next());
    assert!(radio.is_some_and(|radio| radio.contains("checked")), "{radio:?}");
    let mut ids: Vec<&str> = html
        .split(" id=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    ids.sort_unstable();
    let twice: Vec<&&str> = ids
        .windows(2)
        .filter(|pair| pair[0] == pair[1])
        .map(|pair| &pair[0])
        .collect();
    assert!(twice.is_empty(), "ids used twice: {twice:?}");
    Ok(())
}

/// A range's two boxes apply together, when the user is done: its form sends itself only when
/// submitted (Enter or its Apply button, shown with the script too), and the script sends it
/// when the focus leaves it. A filter of values to tick still applies at once, with its button
/// only for a browser without the script.
#[tokio::test]
async fn a_range_applies_when_the_user_is_done() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin/products").acting_as(&admin).await;
    page.assert_ok();
    let html = page.text();
    let form = |name: &str| {
        html.split(&format!("id=\"nv-filter-form-{name}\""))
            .nth(1)
            .and_then(|rest| rest.split("</form>").next())
            .unwrap_or_default()
            .to_owned()
    };
    let price = form("price_cents");
    assert!(
        price.contains("hx-trigger=\"submit\" data-filter-apply-on-leave>"),
        "{price}"
    );
    assert!(price.contains("<div class=\"nv-filter-foot\">"), "{price}");
    assert!(!price.contains("<noscript>"), "{price}");
    let released = form("released_on");
    assert!(
        released.contains("hx-trigger=\"submit\" data-filter-apply-on-leave>"),
        "{released}"
    );
    let stock = form("in_stock");
    assert!(stock.contains("hx-trigger=\"change, submit\">"), "{stock}");
    assert!(stock.contains("<noscript><div class=\"nv-filter-foot\">"), "{stock}");
    Ok(())
}

/// The link that clears every filter says "Clear" beside the chips, and names what it clears to
/// screen readers.
#[tokio::test]
async fn the_link_beside_the_chips_says_clear() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin/products?in_stock=1").acting_as(&admin).await;
    page.assert_ok();
    let html = page.text();
    let link = html
        .split("<a class=\"nv-link\"")
        .skip(1)
        .map(|rest| rest.split("</a>").next().unwrap_or(""))
        .find(|link| link.contains("aria-label=\"Clear filters\""));
    assert!(
        link.is_some_and(|link| link.contains("href=\"/admin/products\"") && link.contains("<span>Clear</span>")),
        "{link:?}"
    );
    Ok(())
}

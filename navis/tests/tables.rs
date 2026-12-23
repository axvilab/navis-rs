mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::prelude::*;
use navis::{Color, Currency, Icon, MenuGroup, PageSize, Resource, Table};
use support::{Product, User, app, on_each_database, products};

/// A resource that names its columns.
pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
    const ICON: Icon = Icon::Package;
    const GROUP: Option<MenuGroup> = Some(MenuGroup::new("Shop"));

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::id)
            .label("#")
            .searchable()
            .column(Product::name)
            .searchable()
            .sortable()
            .column(Product::sku)
            .copyable()
            .column(Product::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .sortable()
            .column(Product::status)
            .badge()
            .color_for("active", Color::Success)
            .column(Product::in_stock)
            .column(Product::released_on)
            .placeholder("Not released")
            .per_page(PageSize::Rows(10))
    }
}

/// A long table that doesn't count its rows.
pub struct Ledger;

#[navis::resource]
impl Resource for Ledger {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("ledger");

    fn table(table: Table<Product>) -> Table<Product> {
        table.column(Product::name).per_page(PageSize::Rows(10)).without_count()
    }
}

/// A table with page sizes of its own, "All" among them, and links to the first and last page.
pub struct Catalog;

#[navis::resource]
impl Resource for Catalog {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("catalog");

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .page_sizes([PageSize::Rows(5), PageSize::All])
            .per_page(PageSize::Rows(5))
            .extreme_page_links(true)
    }
}

/// A resource generated from its model.
pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

async fn the_menu_lists_the_resources_in_their_groups(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let dashboard = app.get("/admin").acting_as(&admin).await;
    // Signing out is in the user menu only, not on the greeting card as well.
    assert_eq!(
        dashboard.text().matches("action=\"/admin/logout\"").count(),
        1,
        "one way to sign out"
    );
    dashboard
        .assert_ok()
        .assert_see_in_order(&["Dashboard", "href=\"/admin/users\"", "Shop", "href=\"/admin/products\""])
        // The dashboard greets the user and offers the same places, with their
        // counts.
        .assert_see("Welcome, Demo Admin")
        .assert_see_in_order(&[
            "class=\"nv-shortcuts\"",
            "href=\"/admin/users\"",
            "href=\"/admin/products\"",
            "class=\"nv-shortcut-count\"",
        ])
        .assert_dont_see("/create\"")
        .assert_dont_see("Nothing on the dashboard yet");
    Ok(())
}

async fn a_generated_table_shows_what_the_model_shows(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let page = app.get("/admin/users").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("<title>Users · Harbor Supplies</title>")
        .assert_see_in_order(&["Id", "Name", "Email", "Is admin", "Created at"])
        .assert_see("demo@example.com")
        .assert_see("customer@example.com")
        // When a record last changed is a click away, not a column of every list.
        .assert_see_in_order(&["data-col=\"updated_at\"", "data-user-hidden"])
        .assert_dont_see("data-col=\"password\"")
        .assert_dont_see("data-col=\"remember_token\"")
        .assert_dont_see("$argon2")
        .assert_dont_see("$2y$");
    Ok(())
}

async fn cells_show_values_as_their_columns_ask(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 4).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "data-col=\"id\"",
            "Name",
            "Sku",
            "Price",
            "Status",
            "In stock",
            "Released on",
        ])
        .assert_see("$40.99")
        .assert_see("<span class=\"nv-badge\" data-color=\"success\">active</span>")
        .assert_see("<span class=\"nv-badge\" data-color=\"gray\">draft</span>")
        .assert_see("aria-label=\"Yes\"")
        // Each cell names its column, which a phone shows beside the value; the first is the
        // row's title there.
        .assert_see("data-label=\"Name\"")
        .assert_see(" data-first")
        .assert_see("data-label=\"Price\"")
        // "No" is a usual state, grey, not an alarm.
        .assert_see("<span class=\"nv-cell-icon\" data-color=\"gray\" role=\"img\" aria-label=\"No\">")
        .assert_dont_see("data-color=\"danger\" role=\"img\"")
        .assert_see("Jan 5, 2026")
        // A date shows whole, whatever room the texts take.
        .assert_see("data-label=\"Released on\" style=\"--nv-col-cap: none\"")
        .assert_see("is-placeholder\">Not released")
        .assert_see("data-copy=\"SKU-001\"")
        // Newest first until someone sorts.
        .assert_see_in_order(&["Product 04", "Product 03", "Product 02", "Product 01"]);
    Ok(())
}

async fn search_looks_in_the_marked_columns(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 12).await?;

    let found = app.get("/admin/products?search=product+07").acting_as(&admin).await;
    found
        .assert_ok()
        .assert_see("Product 07")
        .assert_dont_see("Product 08")
        .assert_see("value=\"product 07\"");

    // A number finds the row with that id; the sku column isn't searched.
    let by_id = app.get("/admin/products?search=3").acting_as(&admin).await;
    by_id.assert_ok().assert_see("Product 03").assert_dont_see("Product 04");
    app.get("/admin/products?search=SKU-005")
        .acting_as(&admin)
        .await
        .assert_dont_see("Product 05");

    // Characters that mean something in a pattern are searched for as they are.
    app.get("/admin/products?search=%25")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Nothing matches “%”")
        .assert_see("href=\"/admin/products\"");
    Ok(())
}

async fn a_generated_table_searches_its_text_columns(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/users?search=casey")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("customer@example.com")
        .assert_dont_see("<span class=\"nv-cell-text\">demo@example.com");
    Ok(())
}

async fn sorting_follows_the_address_and_ignores_what_it_may_not_sort_by(
    connection: ConnectionConfig,
) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 3).await?;

    app.get("/admin/products?sort=name")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["Product 01", "Product 02", "Product 03"])
        .assert_see("aria-sort=\"ascending\"")
        // The next click sorts the other way.
        .assert_see("href=\"/admin/products?sort=-name\"");

    app.get("/admin/products?sort=-price_cents")
        .acting_as(&admin)
        .await
        .assert_see_in_order(&["$30.99", "$20.99", "$10.99"])
        .assert_see("aria-sort=\"descending\"")
        // The click after that goes back to the table's own order.
        .assert_see("href=\"/admin/products\" hx-get=\"/admin/products\"");

    // `sku` isn't sortable and `password` isn't a column: both are ignored.
    for sort in ["sku", "password", "-", "name;drop"] {
        app.get(format!("/admin/products?sort={sort}"))
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see_in_order(&["Product 03", "Product 02", "Product 01"])
            .assert_dont_see("aria-sort");
    }
    Ok(())
}

async fn pages_keep_the_search_and_the_sort(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 25).await?;

    app.get("/admin/products?sort=name")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Showing 1 to 10 of 25 results")
        .assert_see("Product 10")
        .assert_dont_see("Product 11")
        .assert_see("href=\"/admin/products?sort=name&amp;page=2\"")
        .assert_see("href=\"/admin/products?sort=name&amp;page=3\"")
        .assert_see("class=\"nv-pages\"");

    app.get("/admin/products?sort=name&page=3")
        .acting_as(&admin)
        .await
        .assert_see("Showing 21 to 25 of 25 results")
        .assert_see("Product 25")
        .assert_dont_see("rel=\"next\"");

    // A page past the end shows the last one.
    app.get("/admin/products?sort=name&page=99")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Showing 21 to 25 of 25 results");

    app.get("/admin/products?per_page=25&page=abc")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Showing 1 to 25 of 25 results")
        .assert_dont_see("rel=\"next\"")
        // One page has nothing to go to: no pager at all.
        .assert_dont_see("class=\"nv-pages\"");
    Ok(())
}

async fn a_page_number_past_any_table_is_harmless(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 3).await?;
    for page in ["18446744073709551615", "9223372036854775807", "922337203685477581"] {
        // Not counted: nothing there, and no failure.
        let ledger = app.get(format!("/admin/ledger?page={page}")).acting_as(&admin).await;
        ledger
            .assert_ok()
            .assert_dont_see("Product 01")
            .assert_dont_see("rel=\"next\"");
        // Counted: the last page.
        app.get(format!("/admin/products?page={page}"))
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see("Showing 1 to 3 of 3 results");
    }
    Ok(())
}

async fn an_empty_table_says_so_even_when_searched(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("No products yet");
    app.get("/admin/products?search=rope&sort=name&page=4")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Nothing matches “rope”")
        .assert_see("Try other words, or clear the search.")
        .assert_see("<span class=\"nv-btn-label\">Clear search</span>")
        .assert_dont_see("Clear filters");
    Ok(())
}

async fn the_table_speaks_the_language_of_the_request(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 12).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("Показано з 1 по 10 з 12")
        .assert_see("aria-label=\"Так\"")
        .assert_see("placeholder=\"Пошук\"")
        // The application's own names for its resource, group and column.
        .assert_see("<title>Товари · Harbor Supplies</title>")
        .assert_see("Магазин")
        .assert_see("Назва")
        // Text in a badge stays as it is stored.
        .assert_see("<span class=\"nv-badge\" data-color=\"success\">active</span>")
        .assert_see("<span class=\"nv-badge\" data-color=\"gray\">draft</span>");
    app.get("/admin/products?search=якір")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("Нічого не знайдено за запитом «якір»");
    Ok(())
}

async fn the_table_speaks_german_and_japanese(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 12).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .header("accept-language", "de-DE,de;q=0.9")
        .await
        .assert_ok()
        .assert_see("<html lang=\"de\"")
        .assert_see("1 bis 10 von 12")
        .assert_see("placeholder=\"Suchen\"")
        .assert_see("Mit den ausgewählten Datensätzen")
        .assert_see("Abmelden");
    app.get("/admin/products")
        .acting_as(&admin)
        .header("accept-language", "ja")
        .await
        .assert_ok()
        .assert_see("<html lang=\"ja\"")
        .assert_see("12件中 1〜10件を表示")
        .assert_see("placeholder=\"検索\"")
        .assert_see("ログアウト");
    Ok(())
}

async fn only_those_who_may_enter_see_a_table(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, customer) = app(connection).await?;
    app.get("/admin/products").await.assert_redirect_to("/admin/login");
    app.get("/admin/products").acting_as(&customer).await.assert_forbidden();
    app.get("/admin/nothing-here")
        .acting_as(&admin)
        .await
        .assert_not_found();
    Ok(())
}

/// Moments are kept in UTC and shown by the panel's clocks.
#[tokio::test]
async fn moments_are_shown_in_the_panels_time_zone() -> laravel::Result<()> {
    use laravel::model;
    use navis::Panel;

    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_views(support::views)
        .with_config(|config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", support::sqlite());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(Panel::<User>::new().timezone(laravel::time::tz::TimeZone::get("Europe/Kyiv").unwrap()));
        })
        .create();
    app.travel_to("2026-12-03T22:41:00Z".parse::<laravel::time::Timestamp>()?);
    let admin = app
        .scope(async || {
            laravel::db::transaction(async |tx| support::tables(tx).await).await?;
            laravel::model::create!(User {
                name: "A",
                email: "a@example.com",
                is_admin: true,
                password: "x"
            })
            .await
        })
        .await?;
    // 22:41 UTC on the 3rd is 00:41 on the 4th in Kyiv.
    app.get("/admin/users")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Dec 4, 2026, 12:41")
        .assert_dont_see("12:41:00");
    Ok(())
}

/// The menu in a row of the top bar: ungrouped items as links, each group a drop-down that opens
/// without the script; the brand moves into the top bar. The sidebar stays as a narrow window's
/// drawer. By default the menu is a sidebar.
#[tokio::test]
async fn the_menu_may_be_in_the_top_bar() -> laravel::Result<()> {
    use laravel::model;
    use navis::{Navigation, Panel};

    let (app, admin, _) = support::app(support::sqlite()).await?;
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("data-top-navigation")
        .assert_dont_see("<nav class=\"nv-top-nav\"");

    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_views(support::views)
        .with_config(|config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", support::sqlite());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(Panel::<User>::new().navigation(Navigation::Top));
        })
        .create();
    let admin = app
        .scope(async || {
            laravel::db::transaction(async |tx| support::tables(tx).await).await?;
            laravel::model::create!(User {
                name: "A",
                email: "a@example.com",
                is_admin: true,
                password: "x"
            })
            .await
        })
        .await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(" data-top-navigation")
        .assert_see_in_order(&[
            "<header class=\"nv-topbar\">",
            "<a class=\"nv-topbar-brand\" href=\"/admin/\">",
            "<nav class=\"nv-top-nav\" aria-label=\"Main navigation\">",
            "<a class=\"nv-top-nav-item\" href=\"/admin/\"",
            "<details class=\"nv-dd\" data-dropdown data-placement=\"bottom-start\">",
            "<summary class=\"nv-top-nav-item nv-dd-trigger is-active\" data-dropdown-trigger>",
            "<span>Shop</span>",
            "href=\"/admin/products\" aria-current=\"page\">",
            "</nav>",
        ])
        .assert_see("<aside class=\"nv-sidebar\"")
        // The drawer opens without the script there too.
        .assert_see("href=\"#nv-sidebar\"")
        .assert_see("<a class=\"nv-scrim\" href=\"#content\"");
    Ok(())
}

async fn a_table_offers_its_own_page_sizes(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 12).await?;
    let rows = |html: String| html.matches("<tr data-key=").count();
    let page = app.get("/admin/catalog").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("<option value=\"5\" selected>5</option>")
        .assert_see("<option value=\"all\">All</option>")
        .assert_dont_see("<option value=\"25\"")
        // The last page is a link of its own; the first is where the table is.
        .assert_see("href=\"/admin/catalog?page=3\" hx-get=\"/admin/catalog?page=3\" rel=\"last\"")
        .assert_dont_see("rel=\"first\"");
    assert_eq!(rows(page.text()), 5);
    let all = app.get("/admin/catalog?per_page=all").acting_as(&admin).await;
    all.assert_ok().assert_dont_see("rel=\"next\"");
    assert_eq!(rows(all.text()), 12);
    // A size the table doesn't offer is its first.
    let other = app.get("/admin/catalog?per_page=10").acting_as(&admin).await;
    assert_eq!(rows(other.text()), 5);
    Ok(())
}

on_each_database! {
    a_table_offers_its_own_page_sizes => "navis_tables_page_sizes",
    a_page_number_past_any_table_is_harmless => "navis_tables_page_overflow",
    the_menu_lists_the_resources_in_their_groups => "navis_tables_1",
    a_generated_table_shows_what_the_model_shows => "navis_tables_2",
    cells_show_values_as_their_columns_ask => "navis_tables_3",
    search_looks_in_the_marked_columns => "navis_tables_4",
    a_generated_table_searches_its_text_columns => "navis_tables_5",
    sorting_follows_the_address_and_ignores_what_it_may_not_sort_by => "navis_tables_6",
    pages_keep_the_search_and_the_sort => "navis_tables_7",
    an_empty_table_says_so_even_when_searched => "navis_tables_8",
    the_table_speaks_the_language_of_the_request => "navis_tables_9",
    only_those_who_may_enter_see_a_table => "navis_tables_10",
    the_table_speaks_german_and_japanese => "navis_tables_11",
}

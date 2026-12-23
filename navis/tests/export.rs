mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::create;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{Currency, Direction, Resource, Table};
use support::{AuditEntry, AuditEntryPolicy, Product, User, app, on_each_database, products};

/// A table that may be downloaded: money in cents, a computed column, one hidden by default.
pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .searchable()
            .sortable()
            .column(Product::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .column(Product::in_stock)
            .toggleable()
            .column(Product::released_on)
            .sortable()
            .column(Product::notes)
            .column(Product::sku)
            .hidden_by_default()
            .computed("double", |product: &Product| product.price_cents * 2)
            .label("Double")
            .money_minor(Currency::USD)
            .filter(Product::status)
            .default_sort(Product::name, Direction::Ascending)
            .export_csv()
    }
}

/// Not offered for download.
pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

/// Only admins see it, so only they may download it.
pub struct AuditEntries;

#[navis::resource(policy = AuditEntryPolicy)]
impl Resource for AuditEntries {
    type Model = AuditEntry;

    fn table(table: Table<AuditEntry>) -> Table<AuditEntry> {
        table.column(AuditEntry::what).export_csv()
    }
}

/// The text of a CSV download, without its byte order mark, which it must start with.
fn csv(response: &TestResponse) -> String {
    let text = response.text();
    let rest = text.strip_prefix('\u{feff}');
    assert!(rest.is_some(), "no byte order mark: {text:?}");
    rest.unwrap_or_default().to_owned()
}

async fn the_toolbar_offers_the_table_as_it_is(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 3).await?;
    app.get("/admin/products?search=product&status=draft&sort=-name&page=2&per_page=10")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/products/export?search=product&amp;status=draft&amp;sort=-name\"")
        .assert_see_in_order(&["title=\"Export as CSV\"", "<span class=\"nv-btn-label\">Export</span>"]);
    app.get("/admin/users")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("Export as CSV");
    app.get("/admin/users/export")
        .acting_as(&admin)
        .await
        .assert_not_found();
    Ok(())
}

async fn the_file_holds_the_rows_as_shown(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 6).await?;
    app.scope(async || {
        create!(Product {
            name: "=HYPERLINK(\"x\")",
            sku: "SKU-X",
            price_cents: 50,
            status: "active",
            notes: "Rope, \"tarred\"\nstrong",
        })
        .await
    })
    .await?;
    let download = app.get("/admin/products/export?status=active").acting_as(&admin).await;
    download
        .assert_ok()
        .assert_header("content-type", "text/csv; charset=utf-8")
        .assert_header_contains("content-disposition", "attachment")
        .assert_header_contains("content-disposition", "products-");
    let text = csv(&download);
    let lines: Vec<&str> = text.split("\r\n").collect();
    // The columns the user sees, headed as the table heads them; the hidden SKU isn't there.
    assert_eq!(lines[0], "Name,Price (USD),In stock,Released on,Notes,Double (USD)");
    // Sorted as the table is, filtered to the active ones; raw values, quoted as needed, a
    // formula made harmless.
    assert_eq!(
        lines[1],
        "\"'=HYPERLINK(\"\"x\"\")\",0.50,false,,\"Rope, \"\"tarred\"\"\nstrong\",1.00"
    );
    assert!(
        text.contains("\r\nProduct 01,10.99,false,2026-01-05,,21.98\r\n"),
        "{text}"
    );
    assert!(text.contains("\r\nProduct 04,40.99,true,,,81.98\r\n"), "{text}");
    assert!(!text.contains("Product 03"), "a draft: {text}");
    assert!(!text.contains("SKU-"), "{text}");
    assert_eq!(lines.len(), 1 + 5 + 1, "{text}");

    // A search and another sort, in the user's language.
    let found = app
        .get("/admin/products/export?search=product+0&sort=-name")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await;
    let text = csv(&found);
    assert!(text.starts_with("Назва,"), "{text}");
    let names: Vec<&str> = text
        .split("\r\n")
        .skip(1)
        .filter_map(|line| line.split(',').next())
        .filter(|name| !name.is_empty())
        .collect();
    assert_eq!(
        names,
        [
            "Product 06",
            "Product 05",
            "Product 04",
            "Product 03",
            "Product 02",
            "Product 01"
        ]
    );
    Ok(())
}

async fn the_file_has_the_users_columns(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    // Without the script the column manager is a form: the SKU shown, "in stock" hidden.
    let chosen = app
        .post("/admin/columns/products")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/products")
        .form([("offered[]", "in_stock"), ("offered[]", "sku"), ("shown[]", "sku")])
        .await;
    chosen.assert_redirect();
    let download = app
        .get("/admin/products/export")
        .acting_as(&admin)
        .with_cookies_from(&chosen)
        .await;
    let text = csv(&download);
    assert!(
        text.starts_with("Name,Price (USD),Released on,Notes,Sku,Double (USD)\r\n"),
        "{text}"
    );
    assert!(
        text.contains("\r\nProduct 01,10.99,2026-01-05,,SKU-001,21.98\r\n"),
        "{text}"
    );
    Ok(())
}

/// A large table is read a chunk at a time and sent as it is read: every row arrives, in order.
async fn a_large_table_comes_in_chunks(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1201).await?;
    let text = csv(&app.get("/admin/products/export").acting_as(&admin).await);
    let rows: Vec<&str> = text.split("\r\n").skip(1).filter(|line| !line.is_empty()).collect();
    assert_eq!(rows.len(), 1201);
    assert!(rows[0].starts_with("Product 01,"), "{}", rows[0]);
    assert!(rows[1200].starts_with("Product 999,"), "{}", rows[1200]);

    // By a column of few values and empty ones, across chunks: each row once, the empty ones
    // last, equal ones in the order of their key.
    for sort in ["released_on", "-released_on"] {
        let text = csv(&app
            .get(format!("/admin/products/export?sort={sort}"))
            .acting_as(&admin)
            .await);
        let rows: Vec<(u32, bool)> = text
            .split("\r\n")
            .skip(1)
            .filter(|line| !line.is_empty())
            .map(|line| {
                let fields: Vec<&str> = line.split(',').collect();
                let number = fields[0].trim_start_matches("Product ").parse().unwrap();
                (number, !fields[3].is_empty())
            })
            .collect();
        assert_eq!(rows.len(), 1201, "{sort}");
        let mut numbers: Vec<u32> = rows.iter().map(|(number, _)| *number).collect();
        let dated = rows.iter().take_while(|(_, dated)| *dated).count();
        assert_eq!(dated, 901, "{sort}: the dated rows come first");
        assert!(rows[dated..].iter().all(|(_, dated)| !dated), "{sort}");
        assert!(numbers[..dated].is_sorted() && numbers[dated..].is_sorted(), "{sort}");
        numbers.sort_unstable();
        numbers.dedup();
        assert_eq!(numbers.len(), 1201, "{sort}: every row once");
    }
    Ok(())
}

async fn whoever_sees_the_table_may_download_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, customer) = app(connection).await?;
    app.scope(async || create!(AuditEntry { what: "signed in" }).await)
        .await?;
    let text = csv(&app.get("/admin/audit-entries/export").acting_as(&admin).await);
    assert_eq!(text, "What\r\nsigned in\r\n");
    let clerk = app
        .scope(async || {
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await
        })
        .await?;
    app.get("/admin/audit-entries/export")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    app.get("/admin/products/export")
        .acting_as(&customer)
        .await
        .assert_forbidden();
    app.get("/admin/products/export")
        .await
        .assert_redirect_to("/admin/login");
    Ok(())
}

on_each_database! {
    the_toolbar_offers_the_table_as_it_is => "navis_export_1",
    the_file_holds_the_rows_as_shown => "navis_export_2",
    the_file_has_the_users_columns => "navis_export_3",
    a_large_table_comes_in_chunks => "navis_export_4",
    whoever_sees_the_table_may_download_it => "navis_export_5",
}

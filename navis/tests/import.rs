//! Importing records from a CSV file: the page that takes the file, its columns matched to the
//! form's fields, and who may.

mod support;

use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{Form, Import, Resource, Table};
use support::{Order, OrderPolicy, Product, User, app, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct ProductInput {
    #[validate(required)]
    pub name: String,
    #[validate(required, unique(Product::sku))]
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
    pub notes: Option<String>,
}

pub struct Products;

#[navis::resource(input = ProductInput)]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table.import_csv(Import::new()).column(Product::name)
    }

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::sku).label("SKU")
    }
}

#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct OrderInput {
    #[validate(required)]
    pub reference: String,
}

/// Only an admin creates these: `OrderPolicy`.
pub struct Orders;

#[navis::resource(input = OrderInput, policy = OrderPolicy)]
impl Resource for Orders {
    type Model = Order;

    fn table(table: Table<Order>) -> Table<Order> {
        table.import_csv(Import::new())
    }
}

/// The application, its private disk, and two who may enter the panel.
async fn shop() -> laravel::Result<(Application, storage::FakeDisk, User, User)> {
    let (app, admin, mut other) = app(sqlite()).await?;
    let disk = app.scope(async || storage::fake("local")).await?;
    app.scope(async || other.update().is_admin(true).await).await?;
    Ok((app, disk, admin, other))
}

async fn send(app: &Application, user: &User, name: &str, bytes: &[u8]) -> TestResponse {
    app.post("/admin/products/import")
        .acting_as(user)
        .header("accept-language", "uk")
        .attach("file", Attachment::from_data(bytes.to_vec(), name))
        .await
}

/// Where the page of the columns of a file is.
async fn sent(app: &Application, user: &User, text: &str) -> String {
    let answer = send(app, user, "products.csv", text.as_bytes()).await;
    let to = answer.header("location").expect("the page of the columns").to_owned();
    assert!(to.contains("/admin/products/import/"), "{to}");
    to
}

#[tokio::test]
async fn a_file_s_columns_are_matched_to_the_form_s_fields() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/products/import\"");
    app.get("/admin/products/import")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("enctype=\"multipart/form-data\"")
        .assert_see("Up to 10,000 rows and 10 MB.");

    let page = sent(&app, &admin, "sku;Price cents;Shelf\nR-1;1200;A4\nR-2;;B1\n").await;
    app.get(&page)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("products.csv")
        .assert_see("Rows: 2")
        .assert_see("<option value=\"0\" selected>sku</option>")
        .assert_see("<option value=\"1\" selected>Price cents</option>")
        .assert_see("<span>R-1</span><span>R-2</span>")
        .assert_see("Columns nothing is taken from: Shelf");
    Ok(())
}

#[tokio::test]
async fn a_required_field_needs_its_column_to_go_on() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    let page = sent(&app, &admin, "Code,Title\nR-1,Rope\n").await;
    // A change of a choice doesn't ask for the rest.
    app.post(&page)
        .acting_as(&admin)
        .form([("columns[sku]", "0")])
        .await
        .assert_ok()
        .assert_dont_see("Choose its column");
    app.post(&page)
        .acting_as(&admin)
        .form([("columns[sku]", "0"), ("_next", "1")])
        .await
        .assert_unprocessable()
        .assert_see("id=\"nv-import-name-error\"")
        .assert_dont_see("id=\"nv-import-sku-error\"");
    // What was chosen is kept, and a column the file hasn't is none.
    app.post(&page)
        .acting_as(&admin)
        .form([("columns[sku]", "0"), ("columns[name]", "9")])
        .await
        .assert_ok();
    app.get(&page)
        .acting_as(&admin)
        .await
        .assert_see("<option value=\"0\" selected>Code</option>")
        .assert_dont_see("<option value=\"1\" selected>Title</option>");
    Ok(())
}

#[tokio::test]
async fn a_file_in_an_old_encoding_is_read_and_may_be_read_another_way() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    // "SKU;Назва" in windows-1251.
    let bytes = [b"SKU;".as_slice(), &[0xCD, 0xE0, 0xE7, 0xE2, 0xE0], b"\nR-1;Rope\n"].concat();
    let answer = send(&app, &admin, "old.csv", &bytes).await;
    let page = answer.header("location").expect("the page of the columns").to_owned();
    app.get(&page)
        .acting_as(&admin)
        .await
        .assert_see("<option value=\"windows-1251\" selected>")
        .assert_see(">Назва</option>");
    app.post(&page)
        .acting_as(&admin)
        .form([("encoding", "windows-1252"), ("separator", ";"), ("columns[sku]", "")])
        .await
        .assert_see("<option value=\"0\" selected>SKU</option>")
        .assert_dont_see(">Назва</option>");
    Ok(())
}

#[tokio::test]
async fn english_headings_are_known_in_any_language() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    let answer = send(&app, &admin, "products.csv", b"Name\nRope\n").await;
    let page = answer.header("location").expect("the page of the columns").to_owned();
    app.get(&page)
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_see("Назва")
        .assert_see("<option value=\"0\" selected>Name</option>");
    Ok(())
}

#[tokio::test]
async fn what_isn_t_a_csv_file_is_refused_with_the_reason() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    for (bytes, why) in [
        (b"PK\x03\x04 a spreadsheet".as_slice(), "Це не файл CSV."),
        (b"SKU,Name\n", "У файлі немає рядків під заголовками."),
        (b"", "Виберіть файл."),
    ] {
        send(&app, &admin, "products.csv", bytes)
            .await
            .assert_unprocessable()
            .assert_see(why);
    }
    app.post("/admin/products/import")
        .acting_as(&admin)
        .await
        .assert_unprocessable()
        .assert_see("Choose a file.");
    Ok(())
}

#[tokio::test]
async fn a_file_is_its_sender_s_only() -> laravel::Result<()> {
    let (app, disk, admin, other) = shop().await?;
    let page = sent(&app, &admin, "SKU\nR-1\n").await;
    app.get(&page).acting_as(&other).await.assert_not_found();
    app.post(&page).acting_as(&other).await.assert_not_found();
    let id = page.rsplit('/').next().unwrap_or_default();
    app.get(format!("/admin/orders/import/{id}"))
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.get("/admin/products/import/..%2F..%2Fsecrets")
        .acting_as(&admin)
        .await
        .assert_not_found();
    let kept = app
        .scope(async || disk.exists(&format!("navis-imports/{id}.csv")).await)
        .await?;
    assert!(kept);
    Ok(())
}

#[tokio::test]
async fn whoever_can_t_create_records_can_t_import_them() -> laravel::Result<()> {
    let (app, admin, mut clerk) = app(sqlite()).await?;
    app.scope(async || clerk.update().is_clerk(true).await).await?;
    app.get("/admin/orders")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_dont_see("/admin/orders/import");
    app.get("/admin/orders/import")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    app.post("/admin/orders/import")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    app.get("/admin/orders/import").acting_as(&admin).await.assert_ok();
    Ok(())
}

#[tokio::test]
async fn the_example_has_the_form_s_fields() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    let example = app.get("/admin/products/import/example").acting_as(&admin).await;
    example.assert_ok();
    let text = example.text();
    assert!(text.trim_start_matches('\u{feff}').starts_with("Name,SKU,"), "{text}");
    assert!(text.ends_with("\r\n"), "{text}");
    Ok(())
}

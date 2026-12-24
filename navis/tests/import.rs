//! Importing records from a CSV file: the page that takes the file, its columns matched to the
//! form's fields, and who may.

mod support;

use laravel::http::Request;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::validation::{Rule, Rules, ValidatesRequest};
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
    pub released_on: Option<laravel::time::civil::Date>,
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

/// One struct for both forms, with the rule the generator writes: the record being changed keeps its
/// own SKU, and is known by the address of its form.
#[laravel::input(fills = Product)]
pub struct PriceInput {
    #[validate(required)]
    pub name: String,
    #[validate(required)]
    pub sku: String,
    #[validate(min_value(0))]
    pub price_cents: i64,
    pub status: String,
    #[validate(max_length(20))]
    pub notes: Option<String>,
}

impl ValidatesRequest for PriceInput {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        let key: Option<i64> = request.route_as("key")?;
        Ok(rules.field("sku", [Rule::unique(Product::sku).ignore(key)]))
    }
}

/// A row whose SKU a product has changes it.
pub struct Prices;

#[navis::resource(input = PriceInput)]
impl Resource for Prices {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("prices");

    fn table(table: Table<Product>) -> Table<Product> {
        table.import_csv(Import::new().match_by(Product::sku))
    }
}

/// A supplier's list: only the products there are.
pub struct Supplies;

#[navis::resource(input = PriceInput)]
impl Resource for Supplies {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("supplies");

    fn table(table: Table<Product>) -> Table<Product> {
        table.import_csv(Import::new().match_by(Product::sku).update_only())
    }
}

/// The same list for users who aren't shown the notes.
pub struct Guarded;

#[navis::resource(input = PriceInput)]
impl Resource for Guarded {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("guarded");

    fn table(table: Table<Product>) -> Table<Product> {
        table.import_csv(Import::new().match_by(Product::sku).update_only())
    }

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::notes).allowed(|_: &navis::PageContext<User>| false)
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
    app.post("/admin/products/_import")
        .acting_as(user)
        .header("accept-language", "uk")
        .attach("file", Attachment::from_data(bytes.to_vec(), name))
        .await
}

/// Where the page of the columns of a file is.
async fn sent(app: &Application, user: &User, text: &str) -> String {
    let answer = send(app, user, "products.csv", text.as_bytes()).await;
    let to = answer.header("location").expect("the page of the columns").to_owned();
    assert!(to.contains("/admin/products/_import/"), "{to}");
    to
}

#[tokio::test]
async fn a_file_s_columns_are_matched_to_the_form_s_fields() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/products/_import\"");
    app.get("/admin/products/_import")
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
    app.post("/admin/products/_import")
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
    app.get(format!("/admin/orders/_import/{id}"))
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.get("/admin/products/_import/..%2F..%2Fsecrets")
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
        .assert_dont_see("/admin/orders/_import");
    app.get("/admin/orders/_import")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    app.post("/admin/orders/_import")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    app.get("/admin/orders/_import").acting_as(&admin).await.assert_ok();
    Ok(())
}

#[tokio::test]
async fn the_example_has_the_form_s_fields() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    let example = app.get("/admin/products/_import/example").acting_as(&admin).await;
    example.assert_ok();
    let text = example.text();
    assert!(text.trim_start_matches('\u{feff}').starts_with("Name,SKU,"), "{text}");
    assert!(text.ends_with("\r\n"), "{text}");
    Ok(())
}

/// Sends `text`, goes on from its columns, and gives the page of the finished check.
async fn check(app: &Application, user: &User, text: &str) -> TestResponse {
    let page = sent(app, user, text).await;
    app.post(&page).acting_as(user).form(next(&[])).await.assert_redirect();
    let check = format!("{page}/check");
    app.get(&check)
        .acting_as(user)
        .await
        .assert_ok()
        .assert_see("hx-trigger=\"load\"");
    app.post(&check).acting_as(user).form([("_token", "of the page")]).await
}

/// The choices of a file with these columns in their order, and the button that goes on.
fn next(more: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
    let columns = [
        ("columns[name]", "0"),
        ("columns[sku]", "1"),
        ("columns[price_cents]", "2"),
        ("columns[status]", "3"),
    ];
    columns
        .into_iter()
        .chain([("_next", "1")])
        .chain(more.iter().copied())
        .collect()
}

#[tokio::test]
async fn rows_are_checked_as_the_form_checks_them_and_nothing_is_written() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    app.scope(async || {
        Product::create()
            .name("Old")
            .sku("TAKEN")
            .price_cents(1)
            .status("draft")
            .await
    })
    .await?;
    let before = app.scope(async || Product::query().count().await).await?;
    let page = check(
        &app,
        &admin,
        "Name,SKU,Price cents,Status\nRope,R-1,1200,draft\nChain,TAKEN,5,draft\nHook,R-1,7,draft\n,R-4,8,draft\nBolt,R-5,many,draft\n",
    )
    .await;
    page.assert_ok()
        .assert_see("Ready to import: 1. To fix: 4.")
        .assert_see("Nothing is written yet.")
        .assert_dont_see("hx-trigger=\"load\"")
        .assert_see_in_order(&[
            "<td>3</td>",
            "Chain",
            "has already been taken",
            "<td>4</td>",
            "Hook",
            "The same value is on line 2.",
            "<td>5</td>",
            "field is required",
            "<td>6</td>",
            "Bolt",
            "isn&#039;t a number.",
        ]);
    let after = app.scope(async || Product::query().count().await).await?;
    assert_eq!(before, after);
    Ok(())
}

#[tokio::test]
async fn numbers_that_read_two_ways_are_asked_about() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    let page = sent(&app, &admin, "Name;SKU;Price cents;Status\nRope;R-1;1.200;draft\n").await;
    // A whole number has no fraction, so its point stands between thousands.
    app.get(&page)
        .acting_as(&admin)
        .await
        .assert_see("<option value=\"comma\" selected>Comma</option>");
    app.post(&page)
        .acting_as(&admin)
        .form(next(&[("decimal", "comma")]))
        .await
        .assert_redirect();
    let check = format!("{page}/check");
    app.post(&check)
        .acting_as(&admin)
        .await
        .assert_see("Every row can be imported.");
    // Another choice is checked anew.
    app.post(&page)
        .acting_as(&admin)
        .form(next(&[("decimal", "point")]))
        .await
        .assert_redirect();
    app.get(&check)
        .acting_as(&admin)
        .await
        .assert_see("hx-trigger=\"load\"");
    app.post(&check)
        .acting_as(&admin)
        .await
        .assert_see("Ready to import: 0. To fix: 1.");
    Ok(())
}

#[tokio::test]
async fn the_check_waits_for_the_columns() -> laravel::Result<()> {
    let (app, _disk, admin, other) = shop().await?;
    let page = sent(&app, &admin, "SKU\nR-1\n").await;
    let check = format!("{page}/check");
    let answer = app.get(&check).acting_as(&admin).await;
    assert_eq!(answer.header("location").map(|to| to.ends_with(&page)), Some(true));
    app.get(&check).acting_as(&other).await.assert_not_found();
    app.post(&check).acting_as(&other).await.assert_not_found();
    Ok(())
}

#[tokio::test]
async fn a_date_that_reads_two_ways_is_asked_about() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    let text = "Name,SKU,Price cents,Status,Released on\nRope,R-1,1200,draft,03/04/2026\n";
    let page = sent(&app, &admin, text).await;
    let released = ("columns[released_on]", "4");
    app.post(&page)
        .acting_as(&admin)
        .form(next(&[released, ("dates", "")]))
        .await
        .assert_unprocessable()
        .assert_see("Choose how the file writes its dates.")
        // What was chosen beside it is kept.
        .assert_see("<option value=\"4\" selected>Released on</option>");
    app.post(&page)
        .acting_as(&admin)
        .form(next(&[released, ("dates", "day")]))
        .await
        .assert_redirect();
    Ok(())
}

async fn names(app: &Application) -> laravel::Result<Vec<String>> {
    app.scope(async || {
        let products = Product::query().order_by(Product::id).get().await?;
        Ok(products.into_iter().map(|product| product.name).collect())
    })
    .await
}

#[tokio::test]
async fn good_rows_are_saved_once_and_the_rest_come_back_as_a_file() -> laravel::Result<()> {
    let (app, _disk, admin, other) = shop().await?;
    let before = names(&app).await?.len();
    let text = "Name,SKU,Price cents,Status\nRope,W-1,1200,draft\n=Bad,W-2,many,draft\nHook,W-3,-7,draft\n";
    let page = sent(&app, &admin, text).await;
    let write = format!("{page}/write");
    // Not before the check is over.
    app.post(&page)
        .acting_as(&admin)
        .form(next(&[]))
        .await
        .assert_redirect();
    app.post(&write)
        .acting_as(&admin)
        .form([("_start", "1")])
        .await
        .assert_redirect();
    assert_eq!(names(&app).await?.len(), before);
    app.post(format!("{page}/check"))
        .acting_as(&admin)
        .await
        .assert_see("Import rows: 2");
    app.post(&write)
        .acting_as(&other)
        .form([("_start", "1")])
        .await
        .assert_not_found();

    app.post(&write)
        .acting_as(&admin)
        .form([("_start", "1")])
        .await
        .assert_redirect();
    app.get(&write)
        .acting_as(&admin)
        .await
        .assert_see("hx-trigger=\"load\"");
    for _ in 0..2 {
        // Asked for again, nothing is written again.
        app.post(&write)
            .acting_as(&admin)
            .form([("_token", "of the page")])
            .await
            .assert_ok()
            .assert_see("The import is over")
            .assert_see("Saved: 2. Not saved: 1.")
            .assert_dont_see("hx-trigger=\"load\"");
    }
    let saved = names(&app).await?;
    assert_eq!(saved[before..], ["Rope", "Hook"]);

    // Its other pages lead here, so it isn't started anew.
    for other_page in [page.clone(), format!("{page}/check")] {
        let answer = app.get(&other_page).acting_as(&admin).await;
        assert_eq!(answer.header("location").map(|to| to.ends_with("/write")), Some(true));
    }
    app.post(&write)
        .acting_as(&admin)
        .form([("_start", "1")])
        .await
        .assert_ok();
    assert_eq!(names(&app).await?.len(), before + 2);

    let file = app.get(format!("{page}/unsaved")).acting_as(&admin).await.text();
    assert_eq!(
        file.trim_start_matches('\u{feff}'),
        "Name,SKU,Price cents,Status,What is wrong\r\n'=Bad,W-2,many,draft,Price cents: “many” isn't a number.\r\n"
    );
    app.get(format!("{page}/unsaved"))
        .acting_as(&other)
        .await
        .assert_not_found();
    Ok(())
}

#[tokio::test]
async fn a_row_the_server_stopped_at_isn_t_written_again() -> laravel::Result<()> {
    let (app, disk, admin, _) = shop().await?;
    let before = names(&app).await?.len();
    let text = "Name,SKU,Price cents,Status\nRope,S-1,1,draft\nHook,S-2,2,draft\n";
    let page = sent(&app, &admin, text).await;
    app.post(&page)
        .acting_as(&admin)
        .form(next(&[]))
        .await
        .assert_redirect();
    app.post(format!("{page}/check")).acting_as(&admin).await.assert_ok();
    let write = format!("{page}/write");
    app.post(&write)
        .acting_as(&admin)
        .form([("_start", "1")])
        .await
        .assert_redirect();
    let id = page.rsplit('/').next().unwrap_or_default();
    app.scope(async || {
        let begun = r#"{"done":0,"begun":true,"failing":0}"#;
        disk.put(&format!("navis-imports/{id}.written.json"), begun).await
    })
    .await?;
    app.post(&write)
        .acting_as(&admin)
        .await
        .assert_see("Saved: 1. Not saved: 1.")
        .assert_see("The server stopped at this row, which may have been saved");
    assert_eq!(names(&app).await?[before..], ["Hook"]);
    Ok(())
}

/// Imports `text` into the resource at `slug` with the columns it has, and gives the check's page and
/// the last one.
async fn import(app: &Application, user: &User, slug: &str, text: &str) -> (String, String) {
    let answer = app
        .post(format!("/admin/{slug}/_import"))
        .acting_as(user)
        .attach("file", Attachment::from_data(text.as_bytes().to_vec(), "prices.csv"))
        .await;
    let page = answer.header("location").expect("the page of the columns").to_owned();
    let headings = text.lines().next().unwrap_or_default().split(',').enumerate();
    let mut form: Vec<(String, String)> = headings
        .map(|(at, heading)| (format!("columns[{heading}]"), at.to_string()))
        .collect();
    form.push(("_next".to_owned(), "1".to_owned()));
    app.post(&page).acting_as(user).form(form).await.assert_redirect();
    let checked = app
        .post(format!("{page}/check"))
        .acting_as(user)
        .await
        .assert_ok()
        .text();
    let write = format!("{page}/write");
    app.post(&write).acting_as(user).form([("_start", "1")]).await;
    let written = app.post(&write).acting_as(user).await.text();
    (checked, written)
}

async fn two_products(app: &Application) -> laravel::Result<()> {
    app.scope(async || {
        for (name, sku) in [("Rope", "M-1"), ("Hook", "M-2")] {
            Product::create()
                .name(name)
                .sku(sku)
                .price_cents(100)
                .status("draft")
                .notes(Some("Kept".to_owned()))
                .await?;
        }
        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_matched_row_changes_its_record_and_leaves_what_the_file_has_not() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    two_products(&app).await?;
    let before = names(&app).await?.len();
    let text =
        "sku,price_cents,name,status\nM-1,250,Rope,draft\nM-2,-5,Hook,draft\nM-3,70,Chain,draft\nM-1,9,Rope,draft\n";
    let (checked, written) = import(&app, &admin, "prices", text).await;
    assert!(checked.contains("New: 1. To change: 1. To fix: 2."), "{checked}");
    assert!(checked.contains("The same value is on line 2."));
    assert!(written.contains("Saved: 2. Not saved: 2."), "{written}");
    assert_eq!(names(&app).await?.len(), before + 1);
    app.scope(async || {
        let rope = Product::query().filter(Product::sku.eq("M-1")).first_or_fail().await?;
        assert_eq!((rope.price_cents, rope.notes.as_deref()), (250, Some("Kept")));
        let hook = Product::query().filter(Product::sku.eq("M-2")).first_or_fail().await?;
        assert_eq!(hook.price_cents, 100);
        Ok(())
    })
    .await
}

#[tokio::test]
async fn an_import_that_only_updates_adds_nothing() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    two_products(&app).await?;
    let before = names(&app).await?;
    let (checked, written) = import(
        &app,
        &admin,
        "supplies",
        "sku,price_cents,notes\nM-1,300,\nM-9,1,x\n,2,x\n",
    )
    .await;
    assert!(checked.contains("New: 0. To change: 1. To fix: 2."), "{checked}");
    assert!(checked.contains("No record has “M-9” here."));
    assert!(checked.contains("Nothing says which record this row is."));
    assert!(written.contains("Saved: 1. Not saved: 2."), "{written}");
    assert_eq!(names(&app).await?, before);
    app.scope(async || {
        let rope = Product::query().filter(Product::sku.eq("M-1")).first_or_fail().await?;
        // An empty cell empties its field.
        assert_eq!((rope.price_cents, rope.notes), (300, None));
        Ok(())
    })
    .await
}

#[tokio::test]
async fn a_value_the_user_isn_t_shown_isn_t_told_of() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    app.scope(async || {
        // Breaks the rule of its notes.
        let product = Product::create().name("Rope").sku("G-1").price_cents(1);
        let notes = Some("Longer than its rule has it".to_owned());
        product.status("draft").notes(notes).await
    })
    .await?;
    let (checked, written) = import(&app, &admin, "guarded", "sku,name\nG-1,Cord\n").await;
    for page in [checked, written] {
        assert!(
            page.contains("a value you can&#x27;t see here") || page.contains("a value you can&#039;t see here"),
            "{page}"
        );
        assert!(
            !page.contains("otes field") && !page.contains("20 characters"),
            "{page}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_file_near_the_limit_is_read_again() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    let long = "x".repeat(9_000);
    let rows: String = (0..1000).map(|at| format!("B-{at},{long}\n")).collect();
    let page = sent(&app, &admin, &format!("SKU,Shelf\n{rows}")).await;
    app.get(&page)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Rows: 1,000");
    Ok(())
}

#[tokio::test]
async fn rows_of_an_old_mac_s_file_are_told_apart() -> laravel::Result<()> {
    let (app, _disk, admin, _) = shop().await?;
    let before = names(&app).await?.len();
    let text = "Name,SKU,Price cents,Status\rRope,O-1,1,draft\rHook,O-2,many,draft\rBolt,O-3,3,draft\r";
    let page = sent(&app, &admin, text).await;
    app.post(&page)
        .acting_as(&admin)
        .form(next(&[]))
        .await
        .assert_redirect();
    app.post(format!("{page}/check"))
        .acting_as(&admin)
        .await
        .assert_see("<td>3</td>")
        .assert_see("Hook");
    let write = format!("{page}/write");
    app.post(&write)
        .acting_as(&admin)
        .form([("_start", "1")])
        .await
        .assert_redirect();
    app.post(&write)
        .acting_as(&admin)
        .await
        .assert_see("Saved: 2. Not saved: 1.");
    assert_eq!(names(&app).await?[before..], ["Rope", "Bolt"]);
    Ok(())
}

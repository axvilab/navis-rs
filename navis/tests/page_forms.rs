//! Forms on pages of the application's own: the fields of an input struct, what is wrong under
//! them, and the page's `submit` taking what they send.

mod support;

use std::sync::Mutex;

use laravel::testing::prelude::*;
use navis::block::Text;
use navis::{Done, InputForm, Page, PageContext, RecordContext, Resource};
use serde::Serialize;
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
}

/// The shop's settings, kept here.
static SITE_NAME: Mutex<String> = Mutex::new(String::new());

#[laravel::input]
#[validate(anyone)]
pub struct SiteSettings {
    #[validate(required, max_length(20))]
    pub site_name: String,
}

#[derive(Serialize)]
struct Current {
    site_name: String,
}

#[navis::page(slug = "settings", submit = save_settings)]
async fn settings(cx: PageContext<User>) -> navis::Result<Page> {
    let current = Current {
        site_name: SITE_NAME.lock().expect("the settings").clone(),
    };
    Ok(Page::new(cx.text("Settings"))
        .add(Text::new("What the shop is called"))
        .add(
            InputForm::<SiteSettings>::new()
                .fill(current)
                .submit_label("Save settings"),
        ))
}

async fn save_settings(_cx: PageContext<User>, input: SiteSettings) -> navis::Result<Done> {
    *SITE_NAME.lock().expect("the settings") = input.site_name;
    Ok(Done::notice("Settings saved"))
}

/// A product renamed on a page of its own.
#[laravel::input]
#[validate(anyone)]
pub struct Rename {
    #[validate(required)]
    pub name: String,
}

#[navis::page(resource = Products, slug = "rename", submit = rename_product)]
async fn rename(cx: RecordContext<User, Product>) -> navis::Result<Page> {
    Ok(Page::new("Rename").add(InputForm::<Rename>::new().fill(cx.record())))
}

async fn rename_product(cx: RecordContext<User, Product>, input: Rename) -> navis::Result<Done> {
    let mut product = cx.record().clone();
    product.update().name(input.name).await?;
    Ok(Done::notice("Renamed"))
}

#[tokio::test]
async fn a_page_has_a_form_of_its_input_struct() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    *SITE_NAME.lock().expect("the settings") = "Harbor".into();

    app.get("/admin/settings")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("action=\"/admin/settings\"")
        .assert_see("name=\"site_name\"")
        .assert_see("value=\"Harbor\"")
        .assert_see("Save settings");

    // What breaks the rules goes back, with what is wrong under the field.
    app.post("/admin/settings")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/settings")
        .form([("site_name", "")])
        .await
        .assert_redirect_back()
        .assert_invalid(&["site_name"]);
    assert_eq!(*SITE_NAME.lock().expect("the settings"), "Harbor");

    // What keeps them is saved, and the page says so.
    let saved = app
        .post("/admin/settings")
        .acting_as(&admin)
        .form([("site_name", "Harbor Supplies")])
        .await;
    saved.assert_redirect_to("/admin/settings");
    assert_eq!(*SITE_NAME.lock().expect("the settings"), "Harbor Supplies");
    app.get("/admin/settings")
        .acting_as(&admin)
        .with_cookies_from(&saved)
        .await
        .assert_see("Settings saved")
        .assert_see("value=\"Harbor Supplies\"");
    Ok(())
}

/// The framework words its messages in English and names a field by its name; the page says
/// them in the reader's language, naming the field by the label its form shows.
#[tokio::test]
async fn what_is_wrong_is_said_in_the_readers_language() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;

    let sent = app
        .post("/admin/settings")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/settings")
        .header("accept-language", "uk")
        .form([("site_name", "")])
        .await;
    sent.assert_redirect_back();
    app.get("/admin/settings")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .with_cookies_from(&sent)
        .await
        .assert_ok()
        .assert_see("Поле «Site name» обов’язкове.")
        .assert_dont_see("field is required");

    let sent = app
        .post("/admin/settings")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/settings")
        .form([("site_name", "A name far too long for it")])
        .await;
    app.get("/admin/settings")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await
        .assert_see("The Site name field must not be greater than 20 characters.");
    Ok(())
}

#[tokio::test]
async fn a_records_page_has_a_form_too() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;

    app.get("/admin/products/1/rename")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("action=\"/admin/products/1/rename\"")
        .assert_see("value=\"Product 01\"");
    app.post("/admin/products/1/rename")
        .acting_as(&admin)
        .form([("name", "Brass compass")])
        .await
        .assert_redirect_to("/admin/products/1/rename");
    app.assert_database_has("products", serde_json::json!({ "id": 1, "name": "Brass compass" }))
        .await;

    // A page without a submit takes nothing.
    app.post("/admin/products/1/stock")
        .acting_as(&admin)
        .form([("x", "1")])
        .await
        .assert_not_found();
    Ok(())
}

/// A message, its fields named for the form.
#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Message {
    #[validate(required)]
    pub subject: String,
    pub body: String,
    pub urgent: bool,
}

#[navis::page(slug = "write")]
async fn write(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Write").add(
        InputForm::<Message>::new()
            .field(Message::subject)
            .label("Title")
            .placeholder("What it is about")
            .field(Message::body)
            .textarea()
            .wide()
            .helper("Plain text")
            .section("Options")
            .section_description("How it goes out")
            .field(Message::urgent),
    ))
}

#[tokio::test]
async fn a_page_form_describes_its_fields() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/write")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "Title",
            "placeholder=\"What it is about\"",
            "<textarea",
            "name=\"body\"",
            "Plain text",
            "Options",
            "How it goes out",
            "name=\"urgent\"",
        ])
        .assert_see("data-span=\"full\"");
    Ok(())
}

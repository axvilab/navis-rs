//! Forms on pages of the application's own: the fields of an input struct, what is wrong under
//! them, and the form's handler taking what they send.

mod support;

use std::sync::Mutex;

use laravel::prelude::Inject;
use laravel::testing::prelude::*;
use navis::block::Text;
use navis::{Done, InputForm, Page, PageContext, RecordContext, Resource};
use serde::Serialize;
use support::{Product, User, app, app_serving, app_with, products, sqlite};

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

/// The shop's settings on a page of their own, the form's handler saving them.
#[navis::page(slug = "settings")]
async fn settings(cx: PageContext<User>) -> navis::Result<Page> {
    let current = Current {
        site_name: SITE_NAME.lock().expect("the settings").clone(),
    };
    Ok(Page::new(cx.text("Settings"))
        .add(Text::new("What the shop is called"))
        .add(
            InputForm::new()
                .run(save_settings)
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

#[navis::page(resource = Products, slug = "rename")]
async fn rename(cx: RecordContext<User, Product>) -> navis::Result<Page> {
    Ok(Page::new("Rename").add(InputForm::new().run(rename_product).fill(cx.record())))
}

async fn rename_product(cx: RecordContext<User, Product>, input: Rename) -> navis::Result<Done> {
    let mut product = cx.into_record();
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
        .form([("_form", "save_settings"), ("site_name", "")])
        .await
        .assert_redirect_back()
        .assert_invalid_in("save_settings", &["site_name"]);
    assert_eq!(*SITE_NAME.lock().expect("the settings"), "Harbor");

    // What keeps them is saved, and the page says so.
    let saved = app
        .post("/admin/settings")
        .acting_as(&admin)
        .form([("_form", "save_settings"), ("site_name", "Harbor Supplies")])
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

/// A page's form asks before its changes are left, as a resource's does, unless the panel says
/// not to; the forms before signing in never ask.
#[tokio::test]
async fn a_page_form_warns_of_unsaved_changes_as_the_panel_says() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.password_reset()).await?;
    for page in ["/admin/settings", "/admin/profile"] {
        app.get(page)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see("data-unsaved-alert=\"You have unsaved changes. Leave this page?\"")
            .assert_see("data-unsaved-label=\"Leave without saving\"");
    }
    app.get("/admin/forgot-password")
        .await
        .assert_ok()
        .assert_see("<form")
        .assert_dont_see("data-unsaved-alert");

    let (app, admin, _) = app_with(sqlite(), |panel| panel.warn_unsaved(false)).await?;
    app.get("/admin/settings")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("data-unsaved-alert");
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
        .form([("_form", "save_settings"), ("site_name", "")])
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
        .form([("_form", "save_settings"), ("site_name", "A name far too long for it")])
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
        .form([("_form", "rename_product"), ("name", "Brass compass")])
        .await
        .assert_redirect_to("/admin/products/1/rename");
    app.assert_database_has("products", serde_json::json!({ "id": 1, "name": "Brass compass" }))
        .await;

    // A page without a form takes nothing.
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
        InputForm::new()
            .run(send)
            .field(Message::subject)
            .label("Title")
            .placeholder("What it is about")
            .field(Message::body)
            .textarea()
            .wide()
            .helper("Plain text")
            .section("Options")
            .description("How it goes out")
            .field(Message::urgent),
    ))
}

async fn send(_cx: PageContext<User>, message: Message) -> navis::Result<Done> {
    let _ = (message.subject, message.body, message.urgent);
    Ok(Done::notice("Sent"))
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

/// A service the application binds, for a form's handler to take.
pub struct Stamp {
    pub word: &'static str,
}

/// The labels printed, with the stamp's word, the user and the product.
static PRINTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct PrintLabel {
    #[validate(required)]
    pub copies: String,
}

/// A record's page whose form carries its handler.
#[navis::page(resource = Products, slug = "print")]
async fn print(cx: RecordContext<User, Product>) -> navis::Result<Page> {
    Ok(Page::new(format!("Print {}", cx.record().name)).add(
        InputForm::new()
            .run(print_label)
            .field(PrintLabel::copies)
            .helper("How many")
            .submit_label("Print"),
    ))
}

async fn print_label(stamp: Inject<Stamp>, cx: RecordContext<User, Product>, input: PrintLabel) -> navis::Result<Done> {
    let printed = format!(
        "{} {} × {} by {}",
        stamp.word,
        cx.record().name,
        input.copies,
        cx.user().name
    );
    PRINTED.lock().expect("the labels").push(printed);
    Ok(Done::notice("Printed"))
}

#[tokio::test]
async fn a_form_carries_its_handler() -> laravel::Result<()> {
    let (app, admin, _) = app_serving(
        sqlite(),
        |_| {},
        |services| {
            services.instance(Stamp { word: "Fragile" });
        },
    )
    .await?;
    products(&app, 1).await?;

    app.get("/admin/products/1/print")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("action=\"/admin/products/1/print\"")
        .assert_see_in_order(&[
            "name=\"_form\" value=\"print_label\"",
            "name=\"copies\"",
            "How many",
            "Print",
        ]);

    app.post("/admin/products/1/print")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/products/1/print")
        .form([("_form", "print_label"), ("copies", "")])
        .await
        .assert_redirect_back()
        .assert_invalid_in("print_label", &["copies"]);
    app.post("/admin/products/1/print")
        .acting_as(&admin)
        .form([("_form", "print_label"), ("copies", "3")])
        .await
        .assert_redirect_to("/admin/products/1/print");
    assert!(
        PRINTED
            .lock()
            .expect("the labels")
            .contains(&"Fragile Product 01 × 3 by Demo Admin".to_owned())
    );

    // A form the page doesn't have takes nothing.
    app.post("/admin/products/1/print")
        .acting_as(&admin)
        .form([("_form", "form-7"), ("copies", "3")])
        .await
        .assert_not_found();
    Ok(())
}

/// Who was invited and who subscribed, from the two forms of one page.
static PEOPLE: Mutex<Vec<String>> = Mutex::new(Vec::new());

#[laravel::input]
#[validate(anyone)]
pub struct Invite {
    #[validate(required, email)]
    pub email: String,
    #[validate(required)]
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Subscribe {
    #[validate(required, email)]
    pub email: String,
}

/// Two forms on one page, each with its handler, both with a field named `email`; the second
/// names its field before its handler.
#[navis::page(slug = "people")]
async fn people(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("People")
        .add(InputForm::new().run(invite).submit_label("Invite"))
        .add(
            InputForm::new()
                .field(Subscribe::email)
                .label("Newsletter email")
                .run(subscribe)
                .submit_label("Subscribe"),
        ))
}

async fn invite(_cx: PageContext<User>, input: Invite) -> navis::Result<Done> {
    PEOPLE
        .lock()
        .expect("the people")
        .push(format!("invited {} {}", input.name, input.email));
    Ok(Done::notice("Invited"))
}

async fn subscribe(input: Subscribe) -> navis::Result<Done> {
    PEOPLE
        .lock()
        .expect("the people")
        .push(format!("subscribed {}", input.email));
    Ok(Done::notice("Subscribed"))
}

/// The part of a page about its first form and the part about its second.
fn halves(page: &str) -> (String, String) {
    let (first, second) = page.split_once("value=\"subscribe\"").expect("the page's second form");
    (first.to_owned(), second.to_owned())
}

#[tokio::test]
async fn a_page_has_several_forms_each_with_its_handler() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;

    let page = app.get("/admin/people").acting_as(&admin).await;
    page.assert_ok().assert_see_in_order(&[
        "value=\"invite\"",
        "id=\"nv-field-email-invite\"",
        "Invite",
        "value=\"subscribe\"",
        "Newsletter email",
        "id=\"nv-field-email-subscribe\"",
        "Subscribe",
    ]);

    // The first form sent wrong: its errors and what was typed show in it, not in the second.
    let sent = app
        .post("/admin/people")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/people")
        .form([("_form", "invite"), ("email", "not an address"), ("name", "")])
        .await;
    sent.assert_redirect_back()
        .assert_invalid_in("invite", &["email", "name"]);
    let back = app
        .get("/admin/people")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await;
    let (first, second) = halves(&back.text());
    assert!(
        first.contains("value=\"not an address\""),
        "the first form keeps what was typed"
    );
    assert!(first.contains("The Email field must be a valid email address."));
    assert!(first.contains("The Name field is required."));
    assert!(
        !second.contains("not an address"),
        "the second form doesn't take the first's input"
    );
    assert!(!second.contains("nv-field-error"), "the second form shows no error");

    // The second form sent wrong: only it shows what is wrong.
    let sent = app
        .post("/admin/people")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/people")
        .form([("_form", "subscribe"), ("email", "")])
        .await;
    sent.assert_redirect_back().assert_invalid_in("subscribe", &["email"]);
    let back = app
        .get("/admin/people")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await;
    let (first, second) = halves(&back.text());
    assert!(!first.contains("nv-field-error"), "the first form shows no error");
    assert!(second.contains("The Newsletter email field is required."));

    // Each form, sent right, reaches its own handler.
    app.post("/admin/people")
        .acting_as(&admin)
        .form([("_form", "invite"), ("email", "ann@example.com"), ("name", "Ann")])
        .await
        .assert_redirect_to("/admin/people");
    app.post("/admin/people")
        .acting_as(&admin)
        .form([("_form", "subscribe"), ("email", "bob@example.com")])
        .await
        .assert_redirect_to("/admin/people");
    let people = PEOPLE.lock().expect("the people").clone();
    assert!(people.contains(&"invited Ann ann@example.com".to_owned()));
    assert!(people.contains(&"subscribed bob@example.com".to_owned()));

    // Without a `_form` the page takes nothing.
    app.post("/admin/people")
        .acting_as(&admin)
        .form([("email", "bob@example.com")])
        .await
        .assert_status(405);
    Ok(())
}

/// What a form sends under serde's names.
#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
#[serde(rename_all = "camelCase")]
pub struct Renamed {
    pub first_name: String,
    #[serde(rename = "notify")]
    pub tell_customer: bool,
}

async fn save_renamed(_cx: PageContext<User>, input: Renamed) -> navis::Result<Done> {
    let _ = (input.first_name, input.tell_customer);
    Ok(Done::notice("Renamed"))
}

#[test]
fn a_field_is_named_as_serde_reads_it() {
    // A name serde doesn't read stops the form here.
    let _ = navis::block::Block::from(
        InputForm::new()
            .run(save_renamed)
            .field(Renamed::first_name)
            .label("First name")
            .field(Renamed::tell_customer)
            .label("Tell the customer"),
    );
}

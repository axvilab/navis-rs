//! A page's function is a handler as the framework's: beside its context it takes any of the
//! framework's extractors, in any order, and so does its form's handler.
mod support;

use std::sync::Mutex;

use laravel::prelude::{Authenticated, Inject};
use laravel::testing::prelude::*;
use navis::block::{Stat, Text};
use navis::{Done, InputForm, Page, PageContext, RecordContext, Resource};
use support::{Product, User, app_serving, products, sqlite};

/// A service the application binds, for pages to take.
pub struct Greeter {
    pub word: &'static str,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
}

/// A page taking the signed-in user, its context and a service, in an order of its own.
#[navis::page(slug = "greeting")]
async fn greeting(user: Authenticated<User>, cx: PageContext<User>, greeter: Inject<Greeter>) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Greeting"))
        .add(Text::new(format!("{}, {}", greeter.word, user.name)))
        .add(Stat::new("Language", cx.lang()))
        .add(InputForm::new().run(save_note)))
}

/// What the greeting page's form sends.
#[laravel::input]
#[validate(anyone)]
pub struct Note {
    #[validate(required)]
    pub text: String,
}

/// The notes saved, with the service's word and the user who sent them.
static NOTES: Mutex<Vec<String>> = Mutex::new(Vec::new());

async fn save_note(greeter: Inject<Greeter>, cx: PageContext<User>, input: Note) -> navis::Result<Done> {
    let note = format!("{} {} from {}", greeter.word, input.text, cx.user().name);
    NOTES.lock().expect("the notes").push(note);
    Ok(Done::notice("Saved"))
}

/// A record's page taking a service before its context.
#[navis::page(resource = Products, slug = "label")]
async fn label(greeter: Inject<Greeter>, cx: RecordContext<User, Product>) -> navis::Result<Page> {
    Ok(Page::new("Label").add(Text::new(format!("{} {}", greeter.word, cx.record().name))))
}

/// A route of the application's own, outside the panel, that takes a page's context.
async fn outside(cx: PageContext<User>) -> navis::Result<String> {
    Ok(cx.lang().to_owned())
}

async fn app() -> laravel::Result<(Application, User, User)> {
    app_serving(
        sqlite(),
        |routes| {
            routes.get("/outside", outside);
        },
        |services| {
            services.instance(Greeter { word: "Ahoy" });
        },
    )
    .await
}

#[tokio::test]
async fn a_page_takes_extractors_beside_its_context() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;

    app.get("/admin/greeting")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("Ahoy, Demo Admin")
        .assert_see("<div class=\"nv-stat-value\">uk</div>");
    Ok(())
}

#[tokio::test]
async fn a_record_page_takes_extractors_beside_its_context() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    products(&app, 1).await?;

    app.get("/admin/products/1/label")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Ahoy Product 01");
    Ok(())
}

#[tokio::test]
async fn a_page_forms_handler_takes_extractors_before_its_input() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;

    app.post("/admin/greeting")
        .acting_as(&admin)
        .form([("_form", "save_note"), ("text", "hello")])
        .await
        .assert_redirect_to("/admin/greeting");
    assert!(
        NOTES
            .lock()
            .expect("the notes")
            .contains(&"Ahoy hello from Demo Admin".to_owned())
    );
    Ok(())
}

#[tokio::test]
async fn a_context_outside_the_panels_pages_is_an_error() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;

    app.get("/outside").acting_as(&admin).await.assert_status(500);
    Ok(())
}

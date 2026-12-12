//! A page's form that can't be shown as written stops with a message naming what is wrong, as a
//! resource's form does at start: a section with no field after it, a field wider than the form.

mod support;

use laravel::testing::prelude::*;
use navis::block::Block;
use navis::{Columns, Done, InputForm, Page, PageContext};
use support::{User, app, sqlite};

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Message {
    pub subject: String,
    pub body: String,
}

async fn send(_cx: PageContext<User>, message: Message) -> navis::Result<Done> {
    let _ = (message.subject, message.body);
    Ok(Done::notice("Sent"))
}

/// A field spanning four columns of the panel's two.
#[navis::page(slug = "wide")]
async fn wide(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Wide").add(
        InputForm::new()
            .run(send)
            .field(Message::subject)
            .span(Columns::Four)
            .field(Message::body),
    ))
}

/// The same field in a form of four columns.
#[navis::page(slug = "roomy")]
async fn roomy(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Roomy").add(
        InputForm::new()
            .run(send)
            .columns(Columns::Four)
            .field(Message::subject)
            .span(Columns::Four),
    ))
}

#[test]
#[should_panic(expected = "the page's form of `Message` starts a section and names no field after it")]
fn a_section_names_a_field_after_it() {
    let form = InputForm::new().run(send).field(Message::subject).section("Lonely");
    let _ = Block::from(form);
}

#[tokio::test]
async fn a_field_is_no_wider_than_its_form() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/roomy").acting_as(&admin).await.assert_ok();
    let page = app.get("/admin/wide").acting_as(&admin).await;
    // The framework's error page says why, in debug.
    page.assert_status(500)
        .assert_see("spans 4 columns, but the form has 2");
    Ok(())
}

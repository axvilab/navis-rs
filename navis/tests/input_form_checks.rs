//! A page's form whose field is wider than the form stops with a message naming it when the page
//! is drawn: the panel's columns, which a form that sets none takes, are known only then. A
//! section with no field after it doesn't compile.

mod support;

use laravel::testing::prelude::*;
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

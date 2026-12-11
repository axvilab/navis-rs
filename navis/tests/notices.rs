//! Notices: sent from anywhere in a request, with options of their own and the panel's.

mod support;

use std::time::Duration;

use laravel::testing::prelude::*;
use navis::{Color, Done, Icon, InputForm, Notice, Page, PageContext, Size};
use support::{User, app, app_with, sqlite};

/// A page that tells something as it opens.
#[navis::page(slug = "harbor")]
async fn harbor(_cx: PageContext<User>) -> navis::Result<Page> {
    Notice::new("Ship delayed")
        .body("Storm in the bay")
        .color(Color::Warning)
        .icon(Icon::Ship)
        .closes_after(Duration::from_secs(10))
        .link("Track it", "/admin/harbor")
        .size(Size::Large)
        .send();
    Ok(Page::new("Harbor"))
}

#[laravel::input]
#[validate(anyone)]
pub struct Note {
    pub text: String,
}

/// A page whose form tells something from code its handler calls.
#[navis::page(slug = "notes")]
async fn notes(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Notes").add(InputForm::new().run(keep_note)))
}

async fn keep_note(_cx: PageContext<User>, note: Note) -> navis::Result<Done> {
    tell_the_team(&note.text);
    Ok(Done::notice("Kept"))
}

fn tell_the_team(text: &str) {
    Notice::new(format!("Team told: {text}"))
        .color(Color::Info)
        .stays_open()
        .send();
}

#[tokio::test]
async fn a_page_sends_a_notice_with_options_of_its_own() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/harbor")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["id=\"nv-sent-notifications\"", "\"title\":\"Ship delayed\""])
        .assert_see("\"body\":\"Storm in the bay\"")
        .assert_see("\"status\":\"warning\"")
        .assert_see("\"duration\":10000")
        .assert_see("\"link\":{\"label\":\"Track it\",\"url\":\"/admin/harbor\"}")
        .assert_see("\"size\":\"lg\"");
    Ok(())
}

#[tokio::test]
async fn a_notice_sent_while_a_form_is_handled_shows_on_the_next_page() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let sent = app
        .post("/admin/notes")
        .acting_as(&admin)
        .form([("_form", "keep_note"), ("text", "low tide")])
        .await;
    sent.assert_redirect_to("/admin/notes");
    app.get("/admin/notes")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await
        .assert_see_in_order(&[
            "id=\"nv-flashed-notifications\"",
            "Kept",
            "Team told: low tide",
            "\"duration\":null",
        ]);
    Ok(())
}

#[tokio::test]
async fn good_news_closes_after_the_panels_time() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.notices_close_after(Duration::from_secs(3))).await?;
    let sent = app
        .post("/admin/notes")
        .acting_as(&admin)
        .form([("_form", "keep_note"), ("text", "x")])
        .await;
    app.get("/admin/notes")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await
        .assert_see("\"duration\":3000");
    Ok(())
}

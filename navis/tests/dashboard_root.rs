//! An application's own dashboard in a panel at the root of its host.

mod support;

use laravel::prelude::Query;
use laravel::testing::prelude::*;
use navis::block::{Button, Live, Text};
use navis::{Done, InputForm, Page, PageContext, url};
use serde::Serialize;
use support::{User, app_with, sqlite};

#[laravel::query]
#[derive(Serialize, navis::Fields)]
pub struct Found {
    #[default]
    pub city: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Note {
    pub note: String,
}

#[navis::page(dashboard)]
async fn home(_cx: PageContext<User>, Query(chosen): Query<Found>) -> navis::Result<Page> {
    Ok(Page::new("Home")
        .actions([Button::link("Again", url::page::<home>())])
        .add(InputForm::new().filters(&chosen).field(Found::city))
        .add(Live::new(async |Query(chosen): Query<Found>| Ok(Text::new(format!("In {}", chosen.city)))).lazy())
        .add(InputForm::new().run(keep)))
}

async fn keep(_cx: PageContext<User>, _note: Note) -> navis::Result<Done> {
    Ok(Done::notice("Note kept"))
}

#[tokio::test]
async fn the_dashboard_is_the_hosts_first_page() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.path("/")).await?;
    app.get("/?city=Odesa")
        .acting_as(&admin)
        .await
        .assert_ok()
        // Without a label of its own the entry keeps its name.
        .assert_see("href=\"/\" data-label=\"Dashboard\" aria-current=\"page\"")
        .assert_see("href=\"/\"><span class=\"nv-btn-spinner\"")
        .assert_see("<form method=\"get\" action=\"/\"")
        .assert_see("hx-get=\"/?city=Odesa&amp;_part=home\"")
        .assert_see("<form method=\"post\" action=\"/?city=Odesa\"")
        .assert_dont_see("\"//");
    app.get("/?city=Odesa&_part=home")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("In Odesa");
    app.post("/?city=Odesa")
        .acting_as(&admin)
        .form([("_form", "keep"), ("note", "x")])
        .await
        .assert_redirect_to("/?city=Odesa");

    let asked = app.get("/").await;
    asked.assert_redirect_to("/login");
    app.post("/login")
        .with_cookies_from(&asked)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/");
    Ok(())
}

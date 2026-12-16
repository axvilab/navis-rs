//! What a plugin draws with templates and files of its own, and its name.

mod support;

use laravel::foundation::ServiceProvider;
use laravel::http::StatusCode;
use laravel::model::{self, create, model};
use laravel::testing::prelude::*;
use laravel::view::data;
use navis::block::Template;
use navis::{Extension, Language, Page, PageContext, Panel, PanelUser, Plugin, Resource};
use navis_activity::{Activity, ActivityLog, Change, Timeline};
use support::*;

user!(User, full_name);

/// A block of the plugin's on a page of the application's.
#[navis::page(slug = "timeline")]
async fn timeline(_cx: PageContext<User>) -> navis::Result<Page> {
    let changes = ["Shipped <b>today</b>", "Paid"].map(|what| Change {
        what: what.to_owned(),
        by: "Olena".to_owned(),
    });
    Ok(Page::new("Timeline").add(Timeline::new(changes)))
}

#[navis::page(slug = "empty")]
async fn empty(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Empty").add(Timeline::new([])))
}

#[navis::page(slug = "no-template")]
async fn no_template(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("None").add(Template::new("navis-activity::nothing", data! {})))
}

#[navis::page(slug = "no-file")]
async fn no_file(_cx: PageContext<User>) -> navis::Result<Page> {
    let changes: [Change; 0] = [];
    Ok(Page::new("None")
        .add(Template::new("navis-activity::timeline", data! { changes }).script("navis-activity", "nothing.js")))
}

#[navis::page(slug = "no-map")]
async fn no_map(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("None").add(Template::new("navis-activity::timeline", "words")))
}

async fn opened(panel: Panel<User>) -> laravel::Result<(Application, User)> {
    let app = application::<model::Users<User>>("users", "full_name", panel).await?;
    let olena = app
        .scope(async || {
            create!(User {
                full_name: "Olena",
                email: "olena@example.com",
                password: "pw"
            })
            .await
        })
        .await?;
    Ok((app, olena))
}

/// A response's policy, its nonce aside.
fn policy(response: &laravel::testing::TestResponse) -> String {
    let policy = response
        .headers()
        .get("content-security-policy")
        .and_then(|policy| policy.to_str().ok())
        .expect("the panel's policy")
        .to_owned();
    let nonce = policy.split("'nonce-").nth(1).and_then(|rest| rest.split('\'').next());
    nonce.map_or(policy.clone(), |nonce| policy.replace(nonce, ""))
}

#[tokio::test]
async fn a_block_comes_with_its_template_and_files() -> laravel::Result<()> {
    let (app, olena) = opened(Panel::<User>::new().plugin(ActivityLog::new())).await?;
    let page = app.get("/admin/timeline").acting_as(&olena).await;
    page.assert_ok()
        .assert_see("Shipped &lt;b&gt;today")
        .assert_see("title=\"Olena did this\"")
        .assert_see("<link rel=\"stylesheet\" href=\"http://localhost/vendor/navis-activity/timeline.css?id=")
        .assert_see("data-scripts='[\"http://localhost/vendor/navis-activity/timeline.js?id=");
    // The files are served, and load only where the block is, under the panel's own policy.
    app.get("/vendor/navis-activity/timeline.js").await.assert_ok();
    app.get("/vendor/navis-activity/timeline.css").await.assert_ok();
    let list = app.get("/admin/activities").acting_as(&olena).await;
    list.assert_ok().assert_dont_see("vendor/navis-activity");
    assert_eq!(policy(&page), policy(&list));
    app.get("/admin/empty")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_see("Nothing has happened yet");
    Ok(())
}

#[tokio::test]
async fn the_template_says_the_plugins_words_and_the_applications_win() -> laravel::Result<()> {
    let panel = Panel::<User>::new()
        .plugin(ActivityLog::new())
        .languages([Language::En, Language::Uk])
        .translations(Language::Uk, r#"{"Show earlier": "Давніші"}"#);
    let (app, olena) = opened(panel).await?;
    app.get("/admin/timeline")
        .acting_as(&olena)
        .header("accept-language", "uk")
        .await
        .assert_see("Це зробив користувач Olena")
        .assert_see("Давніші")
        .assert_dont_see("Показати раніші");
    Ok(())
}

#[tokio::test]
async fn a_field_is_edited_with_the_plugins_control() -> laravel::Result<()> {
    let (app, olena) = opened(Panel::<User>::new().plugin(ActivityLog::new())).await?;
    app.get("/admin/activities/create")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_see("<label class=\"nv-field-label\" for=\"nv-field-what\"")
        .assert_see("name=\"what\" id=\"nv-field-what\" value=\"\" maxlength=\"80\" required>")
        .assert_see("navis-activity/counted.js?id=");
    // What is wrong comes back on the control.
    let refused = app
        .post("/admin/activities")
        .acting_as(&olena)
        .header("referer", "http://localhost/admin/activities/create")
        .form([("what", "")])
        .await;
    refused.assert_redirect();
    app.get("/admin/activities/create")
        .acting_as(&olena)
        .with_cookies_from(&refused)
        .await
        .assert_see("aria-invalid=\"true\" aria-describedby=\"nv-field-what-error\"");
    Ok(())
}

#[tokio::test]
async fn what_is_not_there_stops_the_page() -> laravel::Result<()> {
    let (app, olena) = opened(Panel::<User>::new().plugin(ActivityLog::new())).await?;
    for page in ["no-template", "no-file", "no-map"] {
        app.get(format!("/admin/{page}"))
            .acting_as(&olena)
            .await
            .assert_status(StatusCode::INTERNAL_SERVER_ERROR);
    }
    Ok(())
}

#[tokio::test]
#[should_panic(expected = "Navis: two plugins of the panel are named `navis-activity`")]
async fn a_plugin_is_added_once() {
    let _ = opened(
        Panel::<User>::new()
            .plugin(ActivityLog::new())
            .plugin(ActivityLog::new()),
    )
    .await;
}

/// Another plugin with a resource at the same address.
struct Copycat;
impl ServiceProvider for Copycat {}
impl<U: PanelUser> Plugin<U> for Copycat {
    const NAME: &'static str = "copycat";

    fn extend(&self, panel: Extension<U>) -> Extension<U> {
        panel.resource::<Copies>()
    }
}

struct Copies;

#[navis::resource(plugin)]
impl Resource for Copies {
    type Model = Activity;
    const SLUG: Option<&'static str> = Some("activities");
}

#[tokio::test]
#[should_panic(expected = "have the address `activities`, one of them of the plugin `copycat`")]
async fn an_address_taken_names_the_plugin() {
    let _ = opened(Panel::<User>::new().plugin(ActivityLog::new()).plugin(Copycat)).await;
}

//! Notices that follow a batch of queued jobs, who may ask about one and stop it, and the bar as
//! a block.

mod support;

use std::time::Duration;

use laravel::queue::{self, BatchId, Queueable, job};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use navis::block::{Live, Progress};
use navis::{Done, InputForm, Notice, Page, PageContext};
use serde_json::Value;
use support::{User, app_configured, sqlite};

mod tables {
    laravel::queue::tables!();
}

#[derive(Queueable)]
struct Letter {
    fails: bool,
}

#[job(tries = 1)]
impl Letter {
    async fn handle(self) -> laravel::Result<()> {
        if self.fails {
            return Err(laravel::Error::msg("the address is gone"));
        }
        Ok(())
    }
}

#[laravel::input]
#[validate(anyone)]
pub struct Mailing {
    pub letters: i64,
    pub failing: i64,
    pub how: String,
}

#[navis::page(slug = "mailing")]
async fn mailing(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Mailing").add(InputForm::new().run(send_letters)))
}

async fn send_letters(_cx: PageContext<User>, sent: Mailing) -> navis::Result<Done> {
    let letters = (0..sent.letters).map(|at| Letter {
        fails: at < sent.failing,
    });
    let batch = match sent.how.as_str() {
        "strict" => queue::batch(letters).await?,
        _ => queue::batch(letters).allow_failures().await?,
    };
    let notice = Notice::new("Sending <letters>").progress(batch);
    Ok(Done::notice(match sent.how.as_str() {
        "plain" => notice,
        "long" => notice.body("Long. ".repeat(300)),
        _ => notice.then("The letters are sent").cancellable(),
    }))
}

/// A page with the bar of a batch, kept up by itself.
#[navis::page(slug = "post-office")]
async fn post_office(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Post office")
        .add(Progress::new("Packed", 340, 1200.0))
        .add(Live::new(sorting).refresh(Duration::from_secs(5))))
}

async fn sorting(cx: PageContext<User>) -> navis::Result<Progress> {
    let batch = match cx.query("batch").and_then(|id| id.parse().ok()) {
        Some(id) => queue::find_batch(id).await?,
        None => None,
    };
    Ok(batch.map_or_else(|| Progress::new("Sorted", 0, 0), |batch| Progress::of("Sorted", &batch)))
}

/// An application whose jobs wait in the database for a worker.
async fn app() -> laravel::Result<(Application, User, User)> {
    app_on("database").await
}

async fn app_on(connection: &'static str) -> laravel::Result<(Application, User, User)> {
    let (app, admin, mut other) = app_configured(
        sqlite(),
        |panel| panel,
        |_| {},
        move |config| config.queue.default = connection.to_owned(),
    )
    .await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| tables::migrate(tx).await).await?;
        other.update().is_admin(true).await
    })
    .await?;
    Ok((app, admin, other))
}

/// Begins a batch as `user`: the answer, whose cookies remember it, and its id.
async fn begin(app: &Application, user: &User, (letters, failing, how): (i64, i64, &str)) -> (TestResponse, String) {
    let sent = app
        .post("/admin/mailing")
        .acting_as(user)
        .header("accept-language", "en")
        .form([
            ("_form", "send_letters".to_owned()),
            ("letters", letters.to_string()),
            ("failing", failing.to_string()),
            ("how", how.to_owned()),
        ])
        .await;
    sent.assert_redirect_to("/admin/mailing");
    let id = app
        .scope(async || {
            laravel::db::table("job_batches")
                .order_by(laravel::db::col("id").desc())
                .value::<String>("id")
                .await
        })
        .await
        .expect("the batches can be read")
        .expect("a batch");
    (sent, id)
}

/// Runs the next `jobs` jobs.
async fn work(app: &Application, jobs: u64) {
    app.command(&format!("queue:work --stop-when-empty --max-jobs={jobs}"))
        .await;
}

/// What the script gets when it asks about `ids`, with the cookies of `from`.
async fn ask(app: &Application, user: &User, ids: &str, from: &TestResponse) -> (TestResponse, Vec<Value>) {
    let answer = app
        .get(format!("/admin/_batches/{ids}"))
        .acting_as(user)
        .header("hx-request", "true")
        .header("accept-language", "en")
        .with_cookies_from(from)
        .await;
    answer.assert_ok();
    let views = serde_json::from_str(&answer.text()).expect("a list of notices");
    (answer, views)
}

/// The notices a page tells the script of.
fn told(page: &TestResponse) -> Vec<Value> {
    let html = page.text();
    let json = html.split("id=\"nv-flashed-notifications\">").nth(1).expect("the JSON");
    serde_json::from_str(json.split("</script>").next().unwrap_or_default()).expect("valid JSON")
}

async fn open(app: &Application, user: &User, from: &TestResponse) -> TestResponse {
    let page = app
        .get("/admin/mailing")
        .acting_as(user)
        .header("accept-language", "en")
        .with_cookies_from(from)
        .await;
    page.assert_ok();
    page
}

fn text<'a>(notice: &'a Value, key: &str) -> &'a str {
    notice[key].as_str().unwrap_or_default()
}

#[tokio::test]
async fn a_notice_follows_its_batch_to_the_good_news() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let (sent, id) = begin(&app, &admin, (3, 0, "loose")).await;

    // On the next page it stays, with a bar that says what it is to a screen reader.
    let page = open(&app, &admin, &sent).await;
    let notices = told(&page);
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert_eq!(text(&notices[0], "title"), "Sending <letters>");
    assert_eq!(
        (text(&notices[0], "status"), &notices[0]["duration"]),
        ("info", &Value::Null)
    );
    assert_eq!(text(&notices[0], "batch"), id);
    let bar = text(&notices[0], "progress");
    for part in [
        "role=\"progressbar\"",
        "aria-label=\"Sending &lt;letters&gt;\"",
        "aria-valuenow=\"0\"",
        "aria-valuemax=\"3\"",
        "aria-valuetext=\"0 / 3\"",
        ">0 / 3<",
        "data-batch-stop",
    ] {
        assert!(bar.contains(part), "{part} in {bar}");
    }
    // Without the script the same is a callout, and "Stop" a link to the page that asks.
    page.assert_see_in_order(&[
        "class=\"nv-kept-notices\"",
        "Sending &lt;letters&gt;",
        "role=\"progressbar\"",
        &format!("href=\"/admin/_batches/{id}\""),
    ]);

    work(&app, 1).await;
    let (asked, views) = ask(&app, &admin, &id, &sent).await;
    assert!(
        text(&views[0], "progress").contains("aria-valuetext=\"1 / 3\""),
        "{views:?}"
    );
    asked.assert_cookie_missing(&format!("navis_batch_{id}"));

    work(&app, 9).await;
    let (first, views) = ask(&app, &admin, &id, &sent).await;
    assert_eq!(text(&views[0], "title"), "The letters are sent");
    assert_eq!(
        (text(&views[0], "status"), &views[0]["progress"]),
        ("success", &Value::Null)
    );
    assert_eq!(views[0]["duration"], 6000);
    // Another tab that follows it hears the same; a page opened after that doesn't say it again.
    let (_, views) = ask(&app, &admin, &id, &first).await;
    assert_eq!(text(&views[0], "title"), "The letters are sent");
    assert_eq!(told(&open(&app, &admin, &first).await), Vec::<Value>::new());
    // A page that comes before any tab asked says it, once.
    let page = open(&app, &admin, &sent).await;
    assert_eq!(text(&told(&page)[0], "title"), "The letters are sent");
    assert_eq!(told(&open(&app, &admin, &page).await), Vec::<Value>::new());
    Ok(())
}

#[tokio::test]
async fn bad_news_says_how_it_ended_and_stays() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let cases = [
        ((3, 1, "loose"), "warning", "2 done, 1 failed", "Sending <letters>"),
        ((3, 3, "strict"), "danger", "Stopped: a job failed", "Sending <letters>"),
        ((0, 0, "loose"), "info", "There was nothing to do.", "Sending <letters>"),
    ];
    for (batch, status, body, title) in cases {
        let (sent, id) = begin(&app, &admin, batch).await;
        work(&app, 9).await;
        let (_, views) = ask(&app, &admin, &id, &sent).await;
        assert_eq!(
            (
                text(&views[0], "status"),
                text(&views[0], "body"),
                text(&views[0], "title")
            ),
            (status, body, title)
        );
        assert_eq!(views[0]["duration"], Value::Null, "it stays");
    }
    // Good news without words of its own says how many.
    let (sent, id) = begin(&app, &admin, (2, 0, "plain")).await;
    work(&app, 9).await;
    let (_, views) = ask(&app, &admin, &id, &sent).await;
    assert_eq!(
        (text(&views[0], "status"), text(&views[0], "body")),
        ("success", "2 done")
    );
    Ok(())
}

#[tokio::test]
async fn only_the_user_who_began_a_batch_may_ask_about_it_or_stop_it() -> laravel::Result<()> {
    let (app, admin, other) = app().await?;
    let (sent, id) = begin(&app, &admin, (3, 0, "loose")).await;
    let (theirs, _) = begin(&app, &other, (1, 0, "loose")).await;
    // By its id, from a session of their own that follows another batch.
    assert_eq!(ask(&app, &other, &id, &theirs).await.1, Vec::<Value>::new());
    // Signed in with the same browser, which still has the cookie.
    assert_eq!(ask(&app, &other, &id, &sent).await.1, Vec::<Value>::new());
    assert_eq!(told(&open(&app, &other, &sent).await), Vec::<Value>::new());
    for from in [&theirs, &sent] {
        for script in ["true", "false"] {
            app.post(format!("/admin/_batches/{id}"))
                .acting_as(&other)
                .header("hx-request", script)
                .with_cookies_from(from)
                .await
                .assert_status(404);
        }
        app.get(format!("/admin/_batches/{id}"))
            .acting_as(&other)
            .with_cookies_from(from)
            .await
            .assert_status(404);
    }
    let batch = app
        .scope(async || queue::find_batch(id.parse::<BatchId>().expect("an id")).await)
        .await?;
    assert!(batch.is_some_and(|batch| !batch.is_cancelled()));
    // Nor what isn't a batch at all.
    assert_eq!(ask(&app, &admin, "nonsense,,", &sent).await.1, Vec::<Value>::new());
    Ok(())
}

#[tokio::test]
async fn a_batch_is_stopped_by_its_button() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let (sent, id) = begin(&app, &admin, (3, 0, "loose")).await;
    work(&app, 1).await;
    let address = format!("/admin/_batches/{id}");
    let stopped = app
        .post(&address)
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("accept-language", "en")
        .with_cookies_from(&sent)
        .await;
    stopped.assert_ok();
    let views: Vec<Value> = serde_json::from_str(&stopped.text())?;
    assert_eq!(text(&views[0], "body"), "Stopped at 1 of 3");
    // The worker skips the rest, which the batch then counts as done; the notice doesn't.
    work(&app, 9).await;
    let (_, views) = ask(&app, &admin, &id, &stopped).await;
    assert_eq!(text(&views[0], "body"), "Stopped at 1 of 3");
    Ok(())
}

#[tokio::test]
async fn without_the_script_stopping_asks_on_a_page() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let (sent, id) = begin(&app, &admin, (3, 0, "loose")).await;
    let address = format!("/admin/_batches/{id}");
    let page = app
        .get(&address)
        .acting_as(&admin)
        .header("accept-language", "en")
        .header("referer", "http://localhost/admin/mailing")
        .with_cookies_from(&sent)
        .await;
    page.assert_ok().assert_see_in_order(&[
        &format!("action=\"{address}\""),
        "name=\"back\" value=\"/admin/mailing\"",
        "Stop this?",
        "What is done stays done",
        "Sending &lt;letters&gt;",
    ]);
    let stopped = app
        .post(&address)
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .form([("back", "/admin/mailing")])
        .await;
    stopped.assert_redirect_to("/admin/mailing");
    let page = app
        .get("/admin/mailing")
        .acting_as(&admin)
        .header("accept-language", "en")
        .with_cookies_from(&sent)
        .with_cookies_from(&stopped)
        .await;
    page.assert_see_in_order(&["class=\"nv-kept-notices\"", "Stopped at 0 of 3"]);
    // Never to another site.
    let (sent, id) = begin(&app, &admin, (3, 0, "loose")).await;
    app.post(format!("/admin/_batches/{id}"))
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .form([("back", "https://example.com/")])
        .await
        .assert_redirect_to("/admin/");
    // With nothing left to stop, the page doesn't ask.
    work(&app, 99).await;
    let (sent, id) = begin(&app, &admin, (1, 0, "loose")).await;
    work(&app, 99).await;
    app.get(format!("/admin/_batches/{id}"))
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await
        .assert_redirect_to("/admin/");
    Ok(())
}

#[tokio::test]
async fn a_batch_without_a_stop_button_is_not_stopped() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let (sent, id) = begin(&app, &admin, (2, 0, "plain")).await;
    let page = open(&app, &admin, &sent).await;
    page.assert_dont_see("data-batch-stop");
    let answer = app
        .post(format!("/admin/_batches/{id}"))
        .acting_as(&admin)
        .header("hx-request", "true")
        .with_cookies_from(&sent)
        .await;
    let views: Vec<Value> = serde_json::from_str(&answer.text())?;
    assert!(views[0]["progress"].is_string(), "still running: {views:?}");
    Ok(())
}

/// The session is saved whole at the end of a request: a page that was on its way while the
/// action ran puts back the one from before it. The batch is remembered all the same.
#[tokio::test]
async fn a_page_on_its_way_meanwhile_does_not_lose_the_batch() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let before = open(&app, &admin, &app.get("/admin/login").await).await;
    let (sent, id) = begin(&app, &admin, (2, 0, "loose")).await;
    let late = open(&app, &admin, &before).await;
    let page = app
        .get("/admin/mailing")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .with_cookies_from(&late)
        .await;
    assert_eq!(text(&told(&page)[0], "batch"), id);
    Ok(())
}

#[tokio::test]
async fn several_batches_are_asked_about_at_once_and_the_oldest_give_way() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let (mut last, mut ids) = (app.get("/admin/login").await, Vec::new());
    let mut answers = Vec::new();
    for _ in 0..6 {
        let mut request = app.post("/admin/mailing").acting_as(&admin).with_cookies_from(&last);
        for answer in &answers {
            request = request.with_cookies_from(answer);
        }
        let sent = request
            .form([
                ("_form", "send_letters"),
                ("letters", "1"),
                ("failing", "0"),
                ("how", "loose"),
            ])
            .await;
        answers.push(std::mem::replace(&mut last, sent));
    }
    app.scope(async || {
        ids = laravel::db::table("job_batches")
            .order_by("id")
            .pluck::<String>("id")
            .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    last.assert_cookie_expired(&format!("navis_batch_{}", ids[0]));
    last.assert_cookie_present(&format!("navis_batch_{}", ids[5]));
    let mut request = app
        .get(format!("/admin/_batches/{}", ids[1..].join(",")))
        .acting_as(&admin)
        .header("hx-request", "true");
    for answer in answers.iter().chain([&last]) {
        request = request.with_cookies_from(answer);
    }
    let views: Vec<Value> = serde_json::from_str(&request.await.text())?;
    assert_eq!(views.len(), 5);
    Ok(())
}

#[tokio::test]
async fn a_pruned_batch_is_forgotten_and_a_missing_table_breaks_no_page() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let (sent, id) = begin(&app, &admin, (2, 0, "loose")).await;
    app.scope(async || laravel::db::table("job_batches").delete().await)
        .await?;
    let (asked, views) = ask(&app, &admin, &id, &sent).await;
    assert_eq!(views, Vec::<Value>::new());
    asked.assert_cookie_expired(&format!("navis_batch_{id}"));
    assert_eq!(told(&open(&app, &admin, &sent).await), Vec::<Value>::new());

    let (sent, _) = begin(&app, &admin, (2, 0, "loose")).await;
    app.scope(async || laravel::db::transaction(async |tx| tx.schema().drop("job_batches").await).await)
        .await?;
    assert_eq!(told(&open(&app, &admin, &sent).await), Vec::<Value>::new());
    Ok(())
}

#[tokio::test]
async fn on_the_sync_connection_the_news_is_there_at_once() -> laravel::Result<()> {
    let (app, admin, _) = app_on("sync").await?;
    let (sent, _) = begin(&app, &admin, (2, 0, "loose")).await;
    let notices = told(&open(&app, &admin, &sent).await);
    assert_eq!(text(&notices[0], "title"), "The letters are sent");
    Ok(())
}

#[tokio::test]
async fn asking_takes_nothing_of_the_users_next_page_and_sends_no_guest_away() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let (sent, id) = begin(&app, &admin, (2, 0, "loose")).await;
    let asked = app
        .get(format!("/admin/_batches/{id}"))
        .acting_as(&admin)
        .header("hx-request", "true")
        .with_cookies_from(&sent)
        .with_session(serde_json::json!({
            "navis.notices": [{ "title": "Kept", "body": null, "color": "Success" }],
            "_flash": { "old": ["navis.notices"], "new": [] },
        }))
        .await;
    let page = app
        .get("/admin/mailing")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .with_cookies_from(&asked)
        .await;
    assert_eq!(told(&page).len(), 2, "the notice kept and the batch's");
    // Signed out meanwhile in another tab.
    let guest = app
        .get(format!("/admin/_batches/{id}"))
        .header("hx-request", "true")
        .with_cookies_from(&sent)
        .await;
    guest.assert_ok().assert_session_missing("navis.next");
    assert_eq!(guest.text(), "[]");
    Ok(())
}

#[tokio::test]
async fn a_batch_nobody_works_on_says_so_to_the_developer() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let (sent, id) = begin(&app, &admin, (2, 0, "loose")).await;
    let (_, views) = ask(&app, &admin, &id, &sent).await;
    assert!(!text(&views[0], "progress").contains("Waiting for a queue worker"));
    app.travel(20.seconds());
    let (_, views) = ask(&app, &admin, &id, &sent).await;
    assert!(text(&views[0], "progress").contains("Waiting for a queue worker"));
    Ok(())
}

#[tokio::test]
async fn a_long_notice_still_fits_its_cookie() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let (sent, _) = begin(&app, &admin, (2, 0, "long")).await;
    let notices = told(&open(&app, &admin, &sent).await);
    assert_eq!(
        (text(&notices[0], "title"), &notices[0]["body"]),
        ("Sending <letters>", &Value::Null)
    );
    Ok(())
}

#[tokio::test]
async fn progress_is_a_block_too() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    let (_, id) = begin(&app, &admin, (4, 1, "loose")).await;
    work(&app, 2).await;
    let look = async |address: String| {
        app.get(&address)
            .acting_as(&admin)
            .header("accept-language", "en")
            .await
    };
    let page = look(format!("/admin/post-office?batch={id}")).await;
    page.assert_see_in_order(&[
        ">Packed<",
        "340 / 1,200",
        "style=\"width: 28.33%\"",
        "data-refresh=\"5.0\"",
        ">Sorted<",
        "1 / 4 · 1 failed",
        "nv-meter-done\" style=\"width: 25.00%\"",
        "nv-meter-failed\" style=\"width: 25.00%\"",
    ]);
    let part = look(format!("/admin/post-office?batch={id}&_part=sorting")).await;
    part.assert_see("role=\"progressbar\"").assert_dont_see("Packed");
    app.scope(async || queue::cancel_batch(id.parse().expect("an id")).await)
        .await?;
    let part = look(format!("/admin/post-office?batch={id}&_part=sorting")).await;
    part.assert_see("Stopped").assert_dont_see("role=\"progressbar\"");
    Ok(())
}

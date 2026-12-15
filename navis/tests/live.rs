//! Live blocks: drawn with their page, or fetched alone by running the page's function again,
//! without taking what the session keeps for the request the user makes.

mod support;

use std::future::IntoFuture;
use std::pin::pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use laravel::prelude::Query;
use laravel::testing::prelude::*;
use navis::block::{Badge, Block, Grid, Live, Section, Stat, Text};
use navis::{Columns, Done, Height, InputForm, Notice, Page, PageContext, RecordContext, Resource, Screens};
use support::{Product, User, app, app_configured, products, sqlite};
use tokio::sync::Notify;

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    pub name: String,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    async fn badge(cx: PageContext<User>) -> navis::Result<Option<Badge>> {
        count(&BADGES, &cx);
        Ok(Some(Badge::new("42")))
    }

    fn screens(screens: Screens<Product>) -> Screens<Product> {
        screens
            .list(|list| list.above(Live::new(async || Ok(Text::new("On the list"))).lazy().refresh(SECOND)))
            .edit(|edit| {
                edit.below(Live::new(async |cx: RecordContext<User, Product>| {
                    Ok(Text::new(format!("Editing {}", cx.record().name)))
                }))
            })
    }
}

const SECOND: Duration = Duration::from_secs(1);

static PAGES: AtomicUsize = AtomicUsize::new(0);
static VISITS: AtomicUsize = AtomicUsize::new(0);
static SALES: AtomicUsize = AtomicUsize::new(0);
static BADGES: AtomicUsize = AtomicUsize::new(0);

/// Counts a run in the requests of the test that counts, `?period=week`: the tests run at once.
fn count(runs: &AtomicUsize, cx: &PageContext<User>) {
    if cx.query("period") == Some("week") {
        runs.fetch_add(1, Ordering::SeqCst);
    }
}

#[laravel::query]
pub struct Period {
    #[default = String::from("month")]
    pub period: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Note {
    #[validate(required)]
    pub note: String,
}

/// Figures of the shop; only an admin gets the sales.
#[navis::page]
async fn today(cx: PageContext<User>) -> navis::Result<Page> {
    count(&PAGES, &cx);
    Ok(Page::new("Today")
        .add(Grid::new(Columns::Two).add(Live::new(visitors).refresh(Duration::from_secs(30))))
        .when(cx.user().is_admin, |page| {
            page.add(Section::new("Money").add(Live::new(sales).lazy().placeholder_height(Height::Medium)))
        }))
}

async fn visitors(cx: PageContext<User>) -> navis::Result<Stat> {
    count(&VISITS, &cx);
    Ok(Stat::new("Visitors", 128))
}

async fn sales(cx: PageContext<User>, Query(chosen): Query<Period>) -> navis::Result<Vec<Block>> {
    count(&SALES, &cx);
    Notice::new("From a live block").send();
    Ok(vec![
        Stat::new("Sales", chosen.period).into(),
        Text::new(format!("For {}", cx.user().name)).into(),
    ])
}

#[navis::page(allowed = admins)]
async fn secrets(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Secrets").add(Live::new(async || Ok("The safe's code"))))
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}

#[tokio::test]
async fn one_block_is_fetched_alone() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let counts = || [&PAGES, &VISITS, &SALES, &BADGES].map(|count| count.swap(0, Ordering::SeqCst));

    // The page: the lazy block waits, with a link that draws everything, its filters kept.
    app.get("/admin/today?period=week&_parts=none")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<div class=\"nv-stat-value\">128</div>")
        .assert_see("data-refresh=\"30.0\"")
        .assert_see("id=\"nv-live-visitors\"")
        .assert_see("id=\"nv-live-sales\"")
        .assert_see("hx-get=\"/admin/today?period=week&amp;_part=sales\"")
        .assert_see("hx-trigger=\"intersect once, navis:live\"")
        .assert_see("href=\"/admin/today?period=week&amp;_parts=all#nv-live-sales\"")
        .assert_see("min-height: 16rem")
        .assert_dont_see("aria-live=\"polite\" data-live")
        .assert_dont_see("For Demo Admin");
    assert_eq!(counts(), [1, 1, 0, 1]);

    // The block alone: the page's function once, its own handler, no other, no menu and badge.
    let part = app.get("/admin/today?period=week&_part=sales").acting_as(&admin).await;
    part.assert_ok()
        .assert_see("<div class=\"nv-stat-value\">week</div>")
        .assert_see("For Demo Admin")
        .assert_dont_see("data-live")
        .assert_dont_see("Visitors")
        .assert_dont_see("nv-nav");
    assert_eq!(counts(), [1, 0, 1, 0]);

    // Without the script: everything with the page.
    app.get("/admin/today?_parts=all")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<div class=\"nv-stat-value\">month</div>")
        .assert_dont_see("nv-live-wait");
    Ok(())
}

#[tokio::test]
async fn a_block_the_user_doesnt_get_cant_be_fetched() -> laravel::Result<()> {
    let (app, admin, customer) = app(sqlite()).await?;
    let clerk = app
        .scope(async || {
            laravel::model::create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await
        })
        .await?;
    let get = |path: &str, user: &User| app.get(path).acting_as(user).header("hx-request", "true");

    get("/admin/today?_part=visitors", &clerk).await.assert_ok();
    get("/admin/today?_part=sales", &clerk).await.assert_not_found();
    get("/admin/today?_part=nothing", &admin).await.assert_not_found();
    get("/admin/secrets?_part=secrets", &admin)
        .await
        .assert_see("The safe&#039;s code");
    get("/admin/secrets?_part=secrets", &clerk).await.assert_forbidden();
    get("/admin/today?_part=visitors", &customer).await.assert_forbidden();

    // Signed out meanwhile: the whole page goes to sign in, and comes back to the page, not to
    // the block.
    let guest = app
        .get("/admin/today?_part=visitors")
        .header("hx-request", "true")
        .header("hx-current-url", "http://localhost/admin/today")
        .await;
    guest.assert_ok().assert_header("hx-redirect", "/admin/login");
    app.post("/admin/login")
        .with_cookies_from(&guest)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin/today");
    Ok(())
}

/// Two blocks with one handler, a closure each, and a live block in what another gives.
#[navis::page]
async fn twins(_cx: PageContext<User>) -> navis::Result<Page> {
    let region = |name: &'static str| Live::new(async move || Ok(Text::new(name))).refresh(Duration::ZERO);
    Ok(Page::new("Twins")
        .actions([Live::new(async || Ok(Text::new("In the header"))).lazy()])
        .add(region("North"))
        .add(region("South"))
        .add(Live::new(async || {
            Ok(Section::new("Around").add(Live::new(visitors).lazy()))
        })))
}

#[tokio::test]
async fn blocks_with_one_handler_stay_apart() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/twins")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "In the header",
            "id=\"nv-live-twins\"",
            "data-refresh=\"1.0\"",
            "North",
            "id=\"nv-live-twins-2\"",
            "South",
            "Around",
            "Visitors",
        ]);
    for (part, shown) in [("twins", "North"), ("twins-2", "South"), ("twins-3", "Visitors")] {
        app.get(format!("/admin/twins?_part={part}"))
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see(shown);
    }
    Ok(())
}

#[navis::page]
async fn broken(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Broken")
        .add(Live::new(fails))
        .add(Live::new(async |_: RecordContext<User, Product>| Ok("No record here")))
        .add(Text::new("The rest of the page")))
}

async fn fails() -> navis::Result<Stat> {
    Err(laravel::Error::msg("the statistics server is down"))
}

#[tokio::test]
async fn a_block_that_fails_leaves_the_page() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app
        .get("/admin/broken")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await;
    page.assert_ok()
        .assert_see("The rest of the page")
        .assert_see("Не вдалося завантажити.")
        .assert_see("Спробувати ще раз")
        .assert_dont_see("statistics server");
    // One for each block, and the script's own.
    assert_eq!(page.text().matches("data-live-again").count(), 3);
    app.get("/admin/broken?_part=fails")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("This could not be loaded.");
    Ok(())
}

/// A form in what a live block gives: the panel couldn't find it again when it is sent.
#[navis::page(slug = "form-in-live")]
async fn form_in_live(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Form").add(Live::new(async || {
        Ok(Section::new("Note").add(InputForm::new().run(keep)))
    })))
}

#[tokio::test]
async fn a_form_in_a_live_block_stops_in_debug() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin/form-in-live").acting_as(&admin).await;
    if cfg!(debug_assertions) {
        page.assert_server_error();
    } else {
        page.assert_ok().assert_dont_see("name=\"note\"");
    }
    Ok(())
}

#[navis::page(resource = Products, slug = "stock")]
async fn stock(cx: RecordContext<User, Product>) -> navis::Result<Page> {
    Ok(Page::new(cx.record().name.clone())
        .add(Live::new(in_stock))
        .add(Live::new(visitors)))
}

async fn in_stock(cx: RecordContext<User, Product>) -> navis::Result<Text> {
    Ok(Text::new(format!("{} is in stock", cx.record().name)))
}

#[tokio::test]
async fn a_records_page_and_the_screens_take_live_blocks() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 2).await?;
    app.get("/admin/products/2/stock")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Product 02 is in stock")
        .assert_see("hx-get=\"/admin/products/2/stock?_part=in_stock\"");
    app.get("/admin/products/2/stock?_part=in_stock")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Product 02 is in stock")
        .assert_dont_see("nv-page-title");

    // On a screen a live block is drawn with it, and never fetched.
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("On the list")
        .assert_dont_see("data-live");
    app.get("/admin/products/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Editing Product 01");
    Ok(())
}

static REACHED: Notify = Notify::const_new();
static GO_ON: Notify = Notify::const_new();

/// A form beside a block whose handler waits for the test.
#[navis::page]
async fn desk(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Desk")
        .add(Live::new(slow).lazy())
        .add(Live::new(visitors).lazy())
        .add(InputForm::new().run(keep)))
}

async fn slow() -> navis::Result<Text> {
    REACHED.notify_one();
    GO_ON.notified().await;
    Ok(Text::new("At last"))
}

async fn keep(_cx: PageContext<User>, _note: Note) -> navis::Result<Done> {
    Ok(Done::notice("Note kept"))
}

/// A block fetched between a form's save and the page after it: what the session keeps for that
/// page, its notice, or what was wrong and what was typed, is still there.
#[tokio::test]
async fn a_fetch_leaves_what_the_next_page_shows() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    for (note, shown) in [("Ship it", "Note kept"), ("", "field is required")] {
        let mut last = app
            .post("/admin/desk")
            .acting_as(&admin)
            .header("referer", "http://localhost/admin/desk")
            .form([("_form", "keep"), ("note", note)])
            .await;
        last.assert_redirect_to("/admin/desk");
        for _ in 0..2 {
            last = app
                .get("/admin/desk?_part=visitors")
                .acting_as(&admin)
                .with_cookies_from(&last)
                .header("hx-request", "true")
                .await;
            last.assert_ok().assert_dont_see(shown);
        }
        let page = app.get("/admin/desk").acting_as(&admin).with_cookies_from(&last).await;
        page.assert_ok().assert_see(shown);
        // Once: the page after it starts clean.
        app.get("/admin/desk")
            .acting_as(&admin)
            .with_cookies_from(&page)
            .await
            .assert_ok()
            .assert_dont_see(shown);
    }
    Ok(())
}

/// Two requests of one session at once. The framework reads the session when a request starts
/// and saves it whole when it ends, so the last one wins: that is why the script drops the
/// fetches on their way before the user's own request goes (`live.js`).
#[tokio::test]
async fn a_fetch_beside_a_request_of_the_users() -> laravel::Result<()> {
    let (app, _, _) = app_configured(
        sqlite(),
        |panel| panel,
        |_| {},
        |config| config.session.driver = laravel::config::session::Driver::Memory,
    )
    .await?;
    let signed_in = app
        .post("/admin/login")
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await;
    let fetch = || {
        app.get("/admin/desk?_part=slow")
            .with_cookies_from(&signed_in)
            .into_future()
    };
    let save = || {
        app.post("/admin/desk")
            .with_cookies_from(&signed_in)
            .form([("_form", "keep"), ("note", "Ship it")])
    };
    let page = || app.get("/admin/desk").with_cookies_from(&signed_in);

    // Dropped, as when the browser aborts it: it saves nothing, and the notice is there.
    {
        let mut fetch = Box::pin(fetch());
        tokio::select! {
            _ = &mut fetch => panic!("the block waits"),
            () = REACHED.notified() => {}
        }
        save().await.assert_redirect_to("/admin/desk");
    }
    page().await.assert_ok().assert_see("Note kept");

    // Left to end after the save, it puts the session from before it back.
    {
        let mut fetch = pin!(fetch());
        tokio::select! {
            _ = &mut fetch => panic!("the block waits"),
            () = REACHED.notified() => {}
        }
        save().await.assert_redirect_to("/admin/desk");
        GO_ON.notify_one();
        fetch.await.assert_ok().assert_see("At last");
    }
    page().await.assert_ok().assert_dont_see("Note kept");

    // Beside signing out, it doesn't sign the user in again.
    {
        let mut fetch = pin!(fetch());
        tokio::select! {
            _ = &mut fetch => panic!("the block waits"),
            () = REACHED.notified() => {}
        }
        app.post("/admin/logout").with_cookies_from(&signed_in).await;
        GO_ON.notify_one();
        fetch.await;
    }
    page().await.assert_redirect_to("/admin/login");
    Ok(())
}

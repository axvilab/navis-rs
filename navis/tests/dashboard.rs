//! The application's own page at the panel's address: its blocks, its filters in the address, its
//! forms, the shortcuts to the resources, and its entry in the menu.

mod support;

use std::time::Duration;

use laravel::Enum;
use laravel::prelude::Query;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use navis::block::{Block, Button, Filters, Live, Section, Shortcuts, Stat};
use navis::{Color, Done, Icon, InputForm, MenuItem, Page, PageContext, Resource, url};
use serde::{Deserialize, Serialize};
use support::{Product, User, app, app_with, products, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    pub name: String,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Week,
    Month,
    Year,
}

#[laravel::query]
#[derive(Debug, Serialize, navis::Fields)]
pub struct Sales {
    #[default = Period::Month]
    pub period: Period,
    pub since: Option<Date>,
    #[default]
    #[validate(max_length(10))]
    pub city: String,
    #[default]
    pub wholesale: bool,
    #[default]
    pub only: Vec<Period>,
}

#[laravel::input]
#[validate(anyone)]
pub struct Note {
    #[validate(required)]
    pub note: String,
}

/// One page for everyone: what only an admin sees is left out for the others.
#[navis::page(dashboard, label = "Today", icon = Icon::Anchor)]
async fn home(cx: PageContext<User>, Query(chosen): Query<Sales>) -> navis::Result<Page> {
    Ok(Page::new("Today in the shop")
        .add(filters(&chosen))
        .add(Stat::new("Period", format!("{:?}", chosen.period)))
        .add(Live::new(visitors).refresh(Duration::from_secs(30)))
        .when(cx.user().is_admin, |page| page.add(Live::new(sales).lazy()))
        .add(Section::new("All of it").add(Shortcuts::new()))
        .add(InputForm::new().run(keep)))
}

fn filters(chosen: &Sales) -> InputForm<Sales, impl navis::Complete, Filters> {
    InputForm::new()
        .filters(chosen)
        .field(Sales::period)
        .buttons()
        .field(Sales::since)
        .label("From")
}

async fn visitors() -> navis::Result<Stat> {
    Ok(Stat::new("Visitors", 128).color(Color::Success))
}

async fn sales(Query(chosen): Query<Sales>) -> navis::Result<Vec<Block>> {
    Ok(vec![
        Stat::new("Sales", format!("{chosen:?}")).into(),
        Shortcuts::new().into(),
    ])
}

async fn keep(_cx: PageContext<User>, Query(chosen): Query<Sales>, note: Note) -> navis::Result<Done> {
    Ok(Done::notice(format!("Kept for {:?}: {}", chosen.period, note.note)))
}

/// Filters on a page that isn't the dashboard, beside what else its address says.
#[navis::page]
async fn journal(_cx: PageContext<User>, Query(chosen): Query<Sales>) -> navis::Result<Page> {
    Ok(Page::new("Journal")
        .add(filters(&chosen))
        .add(Button::link("Home", url::page::<home>())))
}

#[tokio::test]
async fn the_page_is_at_the_panels_address() -> laravel::Result<()> {
    let (app, admin, customer) = app_with(sqlite(), |panel| {
        panel.menu([MenuItem::link("Back to today", url::page::<home>())])
    })
    .await?;
    products(&app, 3).await?;

    let page = app.get("/admin").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("<h1 class=\"nv-page-title\">Today in the shop</h1>")
        // Its entry in the menu, the first and the current one.
        .assert_see("<a class=\"nv-nav-item\" href=\"/admin/\" data-label=\"Today\" aria-current=\"page\">")
        // An anchor, its ring at the top.
        .assert_see("<circle cx=\"12\" cy=\"4\" r=\"2\"")
        .assert_dont_see("data-label=\"Dashboard\"")
        .assert_see("href=\"/admin\" data-label=\"Back to today\"")
        // The shortcuts, and not the panel's greeting.
        .assert_see_in_order(&[
            "class=\"nv-shortcuts\"",
            "href=\"/admin/products\"",
            "nv-shortcut-count\">3",
        ])
        .assert_see("href=\"/admin/products/create\"")
        .assert_dont_see("Welcome, Demo Admin");
    app.get("/admin/journal")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin\"><span class=\"nv-btn-spinner\"");

    app.get("/admin").await.assert_redirect_to("/admin/login");
    app.get("/admin").acting_as(&customer).await.assert_forbidden();
    Ok(())
}

#[tokio::test]
async fn filters_stand_in_the_address() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let get = |path: &str| app.get(path).acting_as(&admin);

    // The defaults: nothing to reset, and the form sends to the page with a plain GET.
    let page = get("/admin").await;
    page.assert_ok()
        .assert_see("<form method=\"get\" action=\"/admin\" id=\"nv-filters\"")
        .assert_see("<div class=\"nv-stat-value\">Month</div>")
        .assert_see("value=\"month\" checked")
        .assert_see("hx-get=\"/admin?_part=sales\"")
        .assert_see("<span class=\"nv-btn-label\">Apply</span>")
        .assert_dont_see("Reset");
    let text = page.text();
    let form = &text[text.find("id=\"nv-filters\"").expect("the form")..];
    let form = &form[..form.find("</form>").expect("its end")];
    assert!(!form.contains("_token") && !form.contains("_form"), "{form}");

    // Something chosen: the page and its live blocks read it, and "Reset" leads back.
    get("/admin?period=week&since=2026-12-01&only[]=week&only[]=year&_parts=none")
        .await
        .assert_ok()
        .assert_see("<div class=\"nv-stat-value\">Week</div>")
        .assert_see("value=\"week\" checked")
        .assert_see("value=\"2026-12-01\"")
        .assert_see("_part=sales\"")
        .assert_see("data-chosen")
        .assert_see("href=\"/admin\" data-loading-indicator hx-get=\"/admin\"");
    get("/admin?period=week&only[]=week&only[]=year&_part=sales")
        .await
        .assert_ok()
        .assert_see("period: Week")
        .assert_see("only: [Week, Year]")
        // A live block takes shortcuts too.
        .assert_see("href=\"/admin/products\"")
        .assert_dont_see("nv-page-title");
    Ok(())
}

/// As the framework reads a query: a missing, blank or wrong value is the field's fallback.
#[tokio::test]
async fn a_wrong_address_shows_the_defaults() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    for query in [
        "period=",
        "period=decade",
        "period[]=week",
        "since=yesterday&wholesale=maybe",
        "city=a-name-that-is-too-long",
        "only=week",
        "period[x][y]=1&only[a]=b",
    ] {
        app.get(format!("/admin?{query}"))
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see("<div class=\"nv-stat-value\">Month</div>")
            .assert_see("value=\"month\" checked")
            .assert_dont_see("Reset");
    }
    Ok(())
}

#[tokio::test]
async fn filters_keep_the_rest_of_the_address() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/journal?tab=a%26b&period=week&only[]=year&_part_of=x")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<input type=\"hidden\" name=\"tab\" value=\"a&amp;b\">")
        .assert_see("<input type=\"hidden\" name=\"_part_of\" value=\"x\">")
        .assert_dont_see("type=\"hidden\" name=\"period\"")
        .assert_dont_see("type=\"hidden\" name=\"only")
        .assert_see("href=\"/admin/journal?tab=a%26b&amp;_part_of=x\"");
    Ok(())
}

#[tokio::test]
async fn a_form_on_the_dashboard_keeps_its_filters() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin?period=week")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<form method=\"post\" action=\"/admin?period=week\"");
    let sent = app
        .post("/admin?period=week")
        .acting_as(&admin)
        .form([("_form", "keep"), ("note", "Ship it")])
        .await;
    sent.assert_redirect_to("/admin?period=week");
    app.get("/admin?period=week")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await
        .assert_ok()
        .assert_see("Kept for Week: Ship it");

    // Sent back with what is wrong, to the same filters.
    let wrong = app
        .post("/admin?period=week")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin?period=week")
        .form([("_form", "keep"), ("note", "")])
        .await;
    wrong.assert_redirect_to("/admin?period=week");
    app.get("/admin?period=week")
        .acting_as(&admin)
        .with_cookies_from(&wrong)
        .await
        .assert_ok()
        .assert_see("field is required")
        .assert_see("value=\"week\" checked");

    // The filters' form runs nothing.
    app.post("/admin")
        .acting_as(&admin)
        .form([("_form", "filters"), ("period", "week")])
        .await
        .assert_not_found();
    Ok(())
}

#[tokio::test]
async fn a_guest_comes_back_to_the_filters() -> laravel::Result<()> {
    let (app, _, _) = app(sqlite()).await?;
    let asked = app.get("/admin?period=week").await;
    asked.assert_redirect_to("/admin/login");
    app.post("/admin/login")
        .with_cookies_from(&asked)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/admin?period=week");
    Ok(())
}

/// A filter whose field has no fallback.
#[laravel::query]
#[derive(Serialize)]
pub struct Strict {
    pub city: String,
}

#[navis::page]
async fn strict(_cx: PageContext<User>, Query(chosen): Query<Strict>) -> navis::Result<Page> {
    Ok(Page::new("Strict").add(InputForm::new().filters(&chosen)))
}

/// A filter of a moment, which the address can't hold as its box writes it.
#[laravel::query]
#[derive(Serialize)]
pub struct Since {
    pub since: Option<Timestamp>,
}

#[navis::page]
async fn moments(_cx: PageContext<User>, Query(chosen): Query<Since>) -> navis::Result<Page> {
    Ok(Page::new("Moments").add(InputForm::new().filters(&chosen)))
}

#[tokio::test]
async fn a_filter_the_address_cant_hold_is_named() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/strict").acting_as(&admin).await.assert_status(400);
    if cfg!(debug_assertions) {
        app.get("/admin/strict?city=Odesa")
            .acting_as(&admin)
            .await
            .assert_status(500)
            .assert_see("has no fallback");
    }
    app.get("/admin/moments")
        .acting_as(&admin)
        .await
        .assert_status(500)
        .assert_see("the filter `since` of `Since` can&#039;t stand in the page&#039;s address");
    Ok(())
}

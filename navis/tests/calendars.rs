//! The calendar beside date, time and date-time boxes: the browser's own box stays and takes
//! typing; the script opens the calendar from the button beside it, in the panel's language,
//! with the week starting where the language (or the panel) says.

mod support;

use laravel::testing::prelude::*;
use laravel::time::Weekday;
use laravel::time::civil::Time;
use navis::{Language, Resource, Table};
use support::{Order, Product, app, app_with, products, sqlite};

#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct StoreOrder {
    #[validate(required)]
    pub reference: String,
    pub is_paid: bool,
    pub ships_at: Option<laravel::time::Timestamp>,
    /// When the courier comes, any day.
    #[fill(skip)]
    pub pickup: Option<Time>,
}

pub struct Orders;

#[navis::resource(input = StoreOrder)]
impl Resource for Orders {
    type Model = Order;
}

/// A table with a range of dates and one of numbers.
pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .filter(Product::released_on)
            .filter(Product::price_cents)
    }
}

const SCRIPT: &str = "http://localhost/vendor/navis/vendor/vanilla-calendar-pro-3.4.2.min.js?id=";

/// Each box stays the browser's own, with the calendar's address, the language's first day
/// and the panel's time zone; its button waits hidden for the script.
#[tokio::test]
async fn date_and_time_boxes_carry_the_calendar() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin/orders/create").acting_as(&admin).await;
    page.assert_ok()
        .assert_see_in_order(&[
            "name=\"ships_at\" id=\"nv-field-ships_at\" type=\"datetime-local\"",
            &format!(" data-calendar=\"\" data-script=\"{SCRIPT}"),
            "data-first-day=\"0\" data-time-zone=\"Europe/Kyiv\">",
            "aria-label=\"Choose a date and time\" data-tooltip=\"Choose a date and time\" data-calendar-open=\"\" aria-haspopup=\"dialog\" aria-expanded=\"false\" hidden=\"\">",
        ])
        .assert_see_in_order(&[
            "name=\"pickup\" id=\"nv-field-pickup\" type=\"time\"",
            " data-calendar=\"\"",
            "aria-label=\"Choose a time\"",
        ])
        .assert_dont_see("&lt;button")
        // The calendar's words, for the script.
        .assert_see("<script type=\"application/json\" id=\"nv-calendar-texts\">")
        .assert_see("\"arrowNext\":{\"month\":\"Next month\"");
    Ok(())
}

/// The week starts where the language starts it: Sunday in English, Monday in Ukrainian;
/// the panel may say otherwise.
#[tokio::test]
async fn the_week_starts_where_the_language_or_the_panel_says() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.languages([Language::Uk, Language::En])).await?;
    app.get("/admin/orders/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-first-day=\"1\"")
        .assert_see("\"arrowNext\":{\"month\":\"Наступний місяць\"");

    let (app, admin, _) = app_with(sqlite(), |panel| panel.first_day(Weekday::Saturday)).await?;
    app.get("/admin/orders/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-first-day=\"6\"")
        .assert_dont_see("data-first-day=\"0\"");
    Ok(())
}

/// A filter's two boxes of dates stack, each with the calendar, which picks both at once; a
/// range of numbers has none.
#[tokio::test]
async fn a_range_of_dates_has_one_calendar_for_both_ends() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 2).await?;
    let page = app
        .get("/admin/products?released_on=2026-01-01..2026-01-31")
        .acting_as(&admin)
        .await;
    page.assert_ok()
        .assert_see_in_order(&[
            "<div class=\"nv-filter-range\" data-input=\"date\">",
            "name=\"released_on:from\" value=\"2026-01-01\"",
            "data-calendar-range=\"nv-filter-released_on\" data-calendar-end=\"from\">",
            "aria-label=\"Choose dates\"",
            "name=\"released_on:to\" value=\"2026-01-31\"",
            "data-calendar-range=\"nv-filter-released_on\" data-calendar-end=\"to\">",
        ])
        .assert_see("<div class=\"nv-filter-range\" data-input=\"number\">");
    let html = page.text();
    let numbers = &html[html.find("data-input=\"number\"").unwrap()..];
    let numbers = &numbers[..numbers.find("</div>\n  </div>").unwrap_or(numbers.len())];
    assert!(!numbers.contains("data-calendar"));
    Ok(())
}

/// The library loads only on pages with such a box; the file is served.
#[tokio::test]
async fn the_calendar_loads_only_where_a_date_is_edited() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    for page in ["/admin", "/admin/orders"] {
        app.get(page)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_dont_see("vanilla-calendar-pro")
            .assert_dont_see("data-calendar");
    }
    app.get("/vendor/navis/vendor/vanilla-calendar-pro-3.4.2.min.js")
        .await
        .assert_ok()
        .assert_see("vanilla-calendar-pro v3.4.2");
    Ok(())
}

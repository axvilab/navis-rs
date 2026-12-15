//! Charts: the rows of the application drawn as lines, bars or a donut, with the same numbers
//! as a table under them.

mod support;

use laravel::testing::prelude::*;
use navis::block::{Chart, Grid, Section, Text, chart};
use navis::{Color, Columns, Currency, Height, Language, Page, PageContext};
use serde_json::Value;
use support::{User, app, app_with, sqlite};

const CHART_JS: &str = "/vendor/navis/vendor/chart-4.6.3.umd.min.js";

struct Month {
    name: &'static str,
    paid: f64,
    refunded: Option<i64>,
}

fn months() -> Vec<Month> {
    vec![
        Month {
            name: "May",
            paid: 1_234.5,
            refunded: Some(-20),
        },
        Month {
            name: "</script><b>\"June\" & 'July'",
            paid: 2_000.0,
            refunded: None,
        },
    ]
}

/// A chart a function of the application's gives back names its rows and its kind.
fn sales() -> Chart<Month, chart::Bars> {
    Chart::bar("Sales", months(), |month| month.name)
        .series("Paid", |month| month.paid)
        .color(Color::Success)
        .series("Refunded", |month| month.refunded)
        .stacked()
        .money(Currency::USD)
}

#[navis::page]
async fn charts(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Charts")
        .add(
            Grid::new(Columns::Two)
                .add(sales().span(Columns::Two).height(Height::Large))
                .add(Chart::line("Visits", [3_usize, 5], ToString::to_string).series("Visitors", |visits| *visits)),
        )
        .add(
            Section::new("By country").add(
                Chart::donut("Orders", [("Norway", 3), ("Japan", -1)], |(country, _)| *country)
                    .series("Orders", |(_, orders)| *orders),
            ),
        ))
}

#[navis::page]
async fn empty_charts(_cx: PageContext<User>) -> navis::Result<Page> {
    let nothing: [f64; 0] = [];
    Ok(Page::new("Empty")
        .add(Chart::bar("Sales", nothing, ToString::to_string).series("Paid", |value| *value))
        .add(Chart::donut("Shares", [0.0], |_| "None").series("Share", |value| *value)))
}

#[navis::page]
async fn twins(_cx: PageContext<User>) -> navis::Result<Page> {
    let one = || Chart::line("Sales", [1, 2], ToString::to_string).series("Paid", |value| *value);
    Ok(Page::new("Twins").add(one()).add(one()))
}

#[navis::page]
async fn no_charts(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Plain").add(Text::new("Words")))
}

/// What is in the attribute `name` of each tag that has it, read back from the HTML.
fn attributes(html: &str, name: &str) -> Vec<String> {
    html.split(&format!(" {name}=\""))
        .skip(1)
        .map(|rest| {
            rest.split('"')
                .next()
                .unwrap_or_default()
                .replace("&quot;", "\"")
                .replace("&#039;", "'")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&amp;", "&")
        })
        .collect()
}

fn drawings(html: &str) -> Vec<Value> {
    attributes(html, "data-chart")
        .iter()
        .map(|json| serde_json::from_str(json).unwrap_or_else(|error| panic!("{error}: {json}")))
        .collect()
}

#[tokio::test]
async fn a_chart_brings_its_numbers_and_the_script_that_draws_them() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin/charts").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("data-part=\"charts\" data-script=\"http://localhost/vendor/navis/js/charts.js?id=")
        .assert_see(&format!("data-library=\"http://localhost{CHART_JS}?id="));
    let html = page.text();
    let drawn = drawings(&html);
    assert_eq!(drawn.len(), 3);

    let sales = &drawn[0];
    assert_eq!(sales["kind"], "bar");
    assert_eq!(sales["stacked"], true);
    assert_eq!(sales["series"][0]["color"], "success");
    assert_eq!(sales["series"][0]["values"], serde_json::json!([1234.5, 2000.0]));
    assert_eq!(
        sales["series"][0]["shown"],
        serde_json::json!(["$1,234.50", "$2,000.00"])
    );
    assert_eq!(sales["series"][1]["values"], serde_json::json!([-20.0, null]));
    assert_eq!(sales["series"][1]["color"], Value::Null);
    assert_eq!(sales["money"]["above"], "$1");
    assert_eq!(sales["money"]["below"], "-$1");

    assert_eq!(drawn[1]["kind"], "line");
    assert_eq!(drawn[2]["kind"], "donut");

    app.get("/vendor/navis/js/charts.js").await.assert_ok();
    app.get(CHART_JS).await.assert_ok();
    Ok(())
}

/// The table under the chart has every number, and the picture is named and points to it.
#[tokio::test]
async fn the_numbers_are_a_table_too() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let html = app.get("/admin/charts").acting_as(&admin).await.text();
    let id = attributes(&html, "aria-details").remove(0);
    let heading = id.replace("-table", "-heading");
    for part in [
        "<summary>Show as a table</summary>".to_owned(),
        format!("<table id=\"{id}\" aria-labelledby=\"{heading}\">"),
        format!("id=\"{heading}\">Sales</h2>"),
        format!("role=\"img\" aria-labelledby=\"{heading}\""),
        "<th scope=\"col\">Paid</th><th scope=\"col\">Refunded</th>".to_owned(),
        "<th scope=\"row\">May</th><td><bdi>$1,234.50</bdi></td><td><bdi>-$20.00</bdi></td>".to_owned(),
        "<td><bdi>$2,000.00</bdi></td><td><bdi>—</bdi></td>".to_owned(),
        // A part below zero has no slice, and the table still says it.
        "<th scope=\"row\">Japan</th><td><bdi>-1</bdi></td>".to_owned(),
    ] {
        assert!(html.contains(&part), "{part} not in {html}");
    }
    Ok(())
}

/// A label is the application's data: whatever is in it stays text.
#[tokio::test]
async fn a_label_can_hold_anything() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let html = app.get("/admin/charts").acting_as(&admin).await.text();
    assert!(!html.contains("</script><b>"), "{html}");
    assert_eq!(drawings(&html)[0]["labels"][1], "</script><b>\"June\" & 'July'");
    Ok(())
}

#[tokio::test]
async fn a_chart_with_nothing_to_draw_says_so() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let html = app.get("/admin/empty-charts").acting_as(&admin).await.text();
    assert_eq!(
        html.matches("<p class=\"nv-chart-empty\">No data yet</p>").count(),
        2,
        "{html}"
    );
    assert!(!html.contains("data-chart="), "{html}");
    // Only the one with rows has a table.
    assert_eq!(html.matches("<summary>Show as a table</summary>").count(), 1);
    Ok(())
}

#[tokio::test]
async fn two_charts_of_one_name_keep_apart() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let html = app.get("/admin/twins").acting_as(&admin).await.text();
    let tables = attributes(&html, "aria-details");
    assert_eq!(tables.len(), 2);
    assert_ne!(tables[0], tables[1]);
    Ok(())
}

#[tokio::test]
async fn a_page_without_a_chart_loads_nothing_of_it() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/no-charts")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("charts.js")
        .assert_dont_see("chart-4.6.3");
    Ok(())
}

/// The headings and the series are captions, translated; a row's name is data. Numbers are
/// written as the reader's language writes them.
#[tokio::test]
async fn a_chart_speaks_the_readers_language() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| {
        panel.translations(
            Language::Uk,
            r#"{"Sales": "Продажі", "Paid": "Сплачено", "May": "Травень"}"#,
        )
    })
    .await?;
    let html = app
        .get("/admin/charts")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .text();
    let sales = &drawings(&html)[0];
    assert_eq!(sales["series"][0]["label"], "Сплачено");
    assert_eq!(sales["labels"][0], "May");
    let shown = sales["series"][0]["shown"][0].as_str().unwrap_or_default().to_owned();
    assert!(shown.contains("234,50"), "{shown}");
    assert!(html.contains("Продажі</h2>"), "{html}");
    assert!(html.contains("<summary>Показати як таблицю</summary>"), "{html}");
    Ok(())
}

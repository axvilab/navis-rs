//! Code in a cell, a badge's colour worked out from the row, and a badge of text as it is.

mod support;

use laravel::Enum;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::block::{CodeLanguage, DataTable};
use navis::testing::PanelTesting;
use navis::{Color, Page, PageContext, Rows, Table, TableAsk, TableData};
use serde::{Deserialize, Serialize};
use support::{User, app_with, sqlite};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    WebBrowser,
}

#[derive(Clone, Debug, navis::TableRow)]
pub struct Visit {
    #[table_row(key)]
    pub id: String,
    pub path: String,
    pub method: String,
    pub agent: Option<String>,
    pub origin: Origin,
    pub status: i32,
    pub sql: Option<String>,
}

#[derive(Default)]
pub struct Visits;

#[navis::table_data]
impl TableData for Visits {
    type Row = Visit;
    type Narrow = ();

    fn table(table: Table<Visits>) -> Table<Visits> {
        table
            .column(Visit::path)
            .code(CodeLanguage::Text)
            .helper(|visit: &Visit| format!("Visit {}", visit.id))
            .column(Visit::method)
            .badge()
            .color_for("GET", Color::Success)
            .color_for("PURGE", Color::Info)
            .color_by(|visit: &Visit| (visit.method == "PURGE").then_some(Color::Danger))
            .column(Visit::agent)
            .badge()
            .column(Visit::origin)
            .badge()
            .column(Visit::status)
            .badge()
            .color_by(|visit: &Visit| match visit.status {
                500.. => Color::Danger,
                400..500 => Color::Warning,
                _ => Color::Success,
            })
            .column(Visit::sql)
            .code(CodeLanguage::Sql)
            .wrap()
            .limit(30)
            .export_csv()
    }

    async fn rows(&self, _ask: TableAsk<'_, Self>) -> navis::Result<Rows<Visit>> {
        let visit = |id: &str, method: &str, status, sql: Option<&str>| Visit {
            id: id.to_owned(),
            path: format!("/orders/{id}"),
            method: method.to_owned(),
            agent: (id == "1").then(|| "curlOnMac".to_owned()),
            origin: Origin::WebBrowser,
            status,
            sql: sql.map(str::to_owned),
        };
        let rows = vec![
            visit(
                "1",
                "GET",
                200,
                Some("select id from orders where port = 'Odesa' limit 10"),
            ),
            visit("2", "POST", 422, Some("select '<b>'")),
            visit("3", "PURGE", 500, None),
        ];
        Ok(Rows::counted(rows, 3))
    }
}

#[navis::page(label = "Visits")]
async fn visits(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Visits").add(DataTable::<Visits>::new()))
}

/// The cells of the column `name`, one of each row, as HTML.
fn cells(page: &TestResponse, name: &str) -> Vec<String> {
    page.text()
        .split(&format!("<td data-col=\"{name}\""))
        .skip(1)
        .filter_map(|rest| rest.split_once("</td>"))
        .map(|(cell, _)| cell.to_owned())
        .collect()
}

fn badge(color: &str, text: &str) -> String {
    format!("<span class=\"nv-badge\" data-color=\"{color}\">{text}</span>")
}

async fn page() -> TestResponse {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let page = app.panel_as(&admin).visit::<visits>().await;
    page.assert_ok();
    page
}

#[tokio::test]
async fn a_badge_shows_text_as_it_is_and_an_enum_in_words() {
    let page = page().await;
    let methods = cells(&page, "method");
    assert!(methods[0].contains(&badge("success", "GET")), "{}", methods[0]);
    assert!(methods[1].contains(&badge("gray", "POST")), "{}", methods[1]);
    let agents = cells(&page, "agent");
    assert!(agents[0].contains(&badge("gray", "curlOnMac")), "{}", agents[0]);
    assert!(agents[1].contains("is-placeholder"), "{}", agents[1]);
    let origins = cells(&page, "origin");
    assert!(origins[0].contains(&badge("gray", "Web browser")), "{}", origins[0]);
}

#[tokio::test]
async fn the_rows_colour_wins_over_the_values() {
    let page = page().await;
    let methods = cells(&page, "method");
    assert!(methods[2].contains(&badge("danger", "PURGE")), "{}", methods[2]);
    let statuses = cells(&page, "status");
    for (cell, (color, text)) in statuses
        .iter()
        .zip([("success", "200"), ("warning", "422"), ("danger", "500")])
    {
        assert!(cell.contains(&badge(color, text)), "{cell}");
    }
}

#[tokio::test]
async fn code_in_a_cell_has_the_colours_of_its_language() {
    let page = page().await;
    let paths = cells(&page, "path");
    assert!(
        paths[0].contains("<code class=\"nv-cell-text nv-cell-code\">/orders/1</code>"),
        "{}",
        paths[0]
    );
    assert!(paths[0].contains("nv-cell-description"), "{}", paths[0]);
    let queries = cells(&page, "sql");
    assert!(
        queries[0].starts_with(" data-align=\"start\" data-label=\"Sql\" data-wrap"),
        "{}",
        queries[0]
    );
    assert!(
        queries[0].contains(
            "<span class=\"nv-code-keyword\">select</span> id <span class=\"nv-code-keyword\">from</span> orders"
        ),
        "{}",
        queries[0]
    );
    // Cut to the column's limit before it is coloured.
    assert!(
        queries[0].contains("…</code>") && !queries[0].contains("Odesa"),
        "{}",
        queries[0]
    );
    assert!(
        queries[1].contains("<span class=\"nv-code-string\">&#039;&lt;b&gt;&#039;</span>"),
        "{}",
        queries[1]
    );
    assert!(
        queries[2].contains("is-placeholder") && !queries[2].contains("<code"),
        "{}",
        queries[2]
    );
    // Like other text, code takes the room the table has to spare.
    page.assert_see("<th scope=\"col\" data-col=\"path\" data-align=\"start\">");
}

#[tokio::test]
async fn a_download_holds_code_and_badges_as_plain_text() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let file = app.get("/admin/visits/export").acting_as(&admin).await;
    file.assert_ok();
    let text = file.text();
    let first = text.lines().nth(1).unwrap_or_default();
    assert_eq!(
        first,
        "/orders/1,GET,curlOnMac,web_browser,200,select id from orders where port = 'Odesa' limit 10"
    );
}

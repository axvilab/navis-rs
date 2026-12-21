//! A table of the application's own rows on a page: its address, search, sort, filters, pages,
//! column manager, download and remembered state, who sees what, and a failing read.

mod support;

use laravel::model::create;
use laravel::routing::Params;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::block::DataTable;
use navis::testing::PanelTesting;
use navis::{
    CanFilter, CanSearch, CanSort, Direction, FilterValue, Page, PageContext, PageSize, RecordContext, Resource, Rows,
    Table, TableAsk, TableData,
};
use support::{Product, User, app_with, products, sqlite};

#[derive(Clone, Debug, navis::TableRow)]
pub struct Trace {
    #[table_row(key)]
    pub id: String,
    pub uri: String,
    pub status: i32,
    pub took_ms: f64,
}

/// Seven requests in memory: `/orders/1` … `/orders/7`, every third a 500, taking 10 ms more each.
fn traces() -> Vec<Trace> {
    (1..=7)
        .map(|at| Trace {
            id: format!("r{at}"),
            uri: format!("/orders/{at}"),
            status: if at % 3 == 0 { 500 } else { 200 },
            took_ms: f64::from(at) * 10.0,
        })
        .collect()
}

#[derive(Default)]
pub struct Traces;

#[navis::table_data]
impl TableData for Traces {
    type Row = Trace;
    type Narrow = ();

    fn table(table: Table<Traces>) -> Table<Traces> {
        table
            .column(Trace::uri)
            .searchable()
            .column(Trace::status)
            .sortable()
            .toggleable()
            .column(Trace::took_ms)
            .sortable()
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .filter(Trace::status)
            .default_sort(Trace::took_ms, Direction::Ascending)
            .page_sizes([PageSize::Rows(3), PageSize::Rows(50)])
            .per_page(PageSize::Rows(50))
            .extreme_page_links(true)
            .export_csv()
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        let mut rows = traces();
        if let Some(search) = ask.search() {
            rows.retain(|row| row.uri.contains(search));
        }
        if let Some(FilterValue::Between { from, to }) = ask.filter(Trace::status) {
            rows.retain(|row| from.is_none_or(|from| row.status >= from) && to.is_none_or(|to| row.status <= to));
        }
        if let Some((column, direction)) = ask.sort() {
            rows.sort_by(|a, b| {
                let order = match column {
                    "status" => a.status.cmp(&b.status),
                    _ => a.took_ms.total_cmp(&b.took_ms),
                };
                if direction == Direction::Descending {
                    order.reverse()
                } else {
                    order
                }
            });
        }
        let total = rows.len() as u64;
        let page = rows
            .into_iter()
            .skip(ask.offset() as usize)
            .take(ask.limit() as usize)
            .collect();
        Ok(Rows::counted(page, total))
    }
}

impl CanSearch for Traces {}
impl CanSort for Traces {}
impl CanFilter for Traces {}

/// The same requests, a page at a time without a count, as an API with a cursor answers.
#[derive(Default)]
pub struct Feed;

#[navis::table_data]
impl TableData for Feed {
    type Row = Trace;
    type Narrow = ();

    fn table(table: Table<Feed>) -> Table<Feed> {
        table
            .column(Trace::uri)
            .per_page(PageSize::Rows(3))
            .page_sizes([PageSize::Rows(3)])
            .without_count()
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        let rows = traces();
        let after = ask.offset() + ask.limit();
        let more = (after as usize) < rows.len();
        let page = rows
            .into_iter()
            .skip(ask.offset() as usize)
            .take(ask.limit() as usize)
            .collect();
        Ok(Rows::more(page, more))
    }
}

/// Requests from a store that is down.
#[derive(Default)]
pub struct Outage;

#[navis::table_data]
impl TableData for Outage {
    type Row = Trace;
    type Narrow = ();

    fn table(table: Table<Outage>) -> Table<Outage> {
        table.column(Trace::uri)
    }

    async fn rows(&self, _ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        Err(laravel::Error::msg("connection refused by 10.0.0.7:9000"))
    }
}

#[navis::page(label = "Requests")]
async fn requests(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Requests").add(DataTable::<Traces>::new()))
}

#[navis::page(label = "Feed", allowed = admins)]
async fn feed(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Feed").add(DataTable::<Feed>::new()))
}

#[navis::page(label = "Outage")]
async fn outage(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Outage").add(DataTable::<Outage>::new()))
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
}

/// The requests of one product, on a page of the product.
#[navis::page(resource = Products, slug = "traffic", label = "Traffic")]
async fn traffic(cx: RecordContext<User, Product>) -> navis::Result<Page> {
    Ok(Page::new(cx.record().name.clone()).add(DataTable::<Traces>::new()))
}

/// Every product's requests, on a page of the resource.
#[navis::page(resource = Products, slug = "all-traffic", label = "All traffic")]
async fn all_traffic(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("All traffic").add(DataTable::<Traces>::new()))
}

/// The requests of one service, its name the end of the page's address.
#[navis::page(slug = "service")]
async fn service(_cx: PageContext<User>, Params(name): Params<String>) -> navis::Result<Page> {
    Ok(Page::new(name).add(DataTable::<Traces>::new()))
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}

/// The requests `page` lists, in its order, each once.
fn shown(page: &TestResponse) -> Vec<String> {
    let text = page.text();
    let mut found: Vec<String> = Vec::new();
    for (at, _) in text.match_indices("/orders/") {
        let uri: String = text[at..].chars().take(9).collect();
        if uri.ends_with(|ch: char| ch.is_ascii_digit()) && !found.contains(&uri) {
            found.push(uri);
        }
    }
    found
}

async fn clerk(app: &laravel::Application) -> User {
    app.scope(async || {
        create!(User {
            name: "Cleo Clerk",
            email: "clerk@example.com",
            is_clerk: true,
            password: "demo-password",
        })
        .await
    })
    .await
    .unwrap()
}

#[tokio::test]
async fn the_page_lists_the_rows_as_the_table_says() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let page = app.panel_as(&admin).visit::<requests>().await;
    page.assert_ok()
        .assert_see("id=\"nv-list\"")
        .assert_see("/admin/columns/traces")
        .assert_see("/admin/requests/export");
    assert_eq!(shown(&page).len(), 7);
    assert_eq!(shown(&page)[0], "/orders/1", "the table's own order");
    // A column of numbers has its heading, its cells and its footer at the end, as a model's has.
    page.assert_see("<th scope=\"col\" data-col=\"took_ms\" data-align=\"end\"")
        .assert_see("<td data-col=\"took_ms\" data-align=\"end\"")
        .assert_see("<th scope=\"col\" data-col=\"uri\" data-align=\"start\"");
}

#[tokio::test]
async fn a_column_of_numbers_is_as_narrow_as_a_models() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let page = app.panel_as(&admin).visit::<requests>().await;
    // Whole numbers and numbers with a fraction, with no kind of their own, keep their width
    // and leave the spare room to the text, as a model's columns do.
    page.assert_ok()
        .assert_see("<th scope=\"col\" data-col=\"status\" data-align=\"end\" data-shrink")
        .assert_see("<th scope=\"col\" data-col=\"took_ms\" data-align=\"end\" data-shrink")
        .assert_dont_see("<th scope=\"col\" data-col=\"uri\" data-align=\"start\" data-shrink");
}

#[tokio::test]
async fn search_sort_filter_and_pages_come_from_the_address() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let open = async |address: &str| app.get(address).acting_as(&admin).await;

    let found = open("/admin/requests?search=orders/5").await;
    found.assert_ok();
    assert_eq!(shown(&found), ["/orders/5"]);

    let sorted = open("/admin/requests?sort=-took_ms").await;
    assert_eq!(shown(&sorted)[0], "/orders/7");

    let failed = open("/admin/requests?status=500..599").await;
    assert_eq!(shown(&failed), ["/orders/3", "/orders/6"]);
    failed.assert_see("Clear filters");

    let second = open("/admin/requests?per_page=3&page=2").await;
    assert_eq!(shown(&second), ["/orders/4", "/orders/5", "/orders/6"]);
    second
        .assert_see("rel=\"first\"")
        .assert_see("rel=\"last\"")
        .assert_see("/admin/requests?per_page=3&amp;page=3");

    let nothing = open("/admin/requests?search=nowhere").await;
    nothing.assert_ok().assert_see("Nothing matches “nowhere”");
}

#[tokio::test]
async fn the_list_answers_its_own_requests_with_the_address_it_shows() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let answer = app
        .get("/admin/requests?search=orders/2&status=1..")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await;
    answer.assert_ok();
    assert_eq!(
        answer.header("HX-Push-Url"),
        Some("/admin/requests?search=orders%2F2&status=1..")
    );
}

#[tokio::test]
async fn a_more_page_has_no_numbers() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let first = app.panel_as(&admin).visit::<feed>().await;
    assert_eq!(shown(&first), ["/orders/1", "/orders/2", "/orders/3"]);
    first.assert_see("rel=\"next\"").assert_dont_see("rel=\"last\"");

    let last = app.get("/admin/feed?page=3").acting_as(&admin).await;
    assert_eq!(shown(&last), ["/orders/7"]);
    last.assert_see("rel=\"prev\"").assert_dont_see("rel=\"next\"");
}

#[tokio::test]
async fn the_page_gates_the_rows_and_a_column_its_own_users() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let clerk = clerk(&app).await;
    app.panel_as(&clerk).visit::<feed>().await.assert_forbidden();
    app.get("/admin/feed/export").acting_as(&clerk).await.assert_forbidden();

    let page = app.panel_as(&clerk).visit::<requests>().await;
    page.assert_ok().assert_dont_see("data-col=\"took_ms\"");
    // Nor sorted by it, which the clerk doesn't see.
    let sorted = app.get("/admin/requests?sort=-took_ms").acting_as(&clerk).await;
    assert_eq!(shown(&sorted)[0], "/orders/1");
    app.panel_as(&admin)
        .visit::<requests>()
        .await
        .assert_see("data-col=\"took_ms\"");
}

#[tokio::test]
async fn the_column_manager_keeps_a_choice_under_the_data_s_name() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let page = app.panel_as(&admin).visit::<requests>().await;
    let chosen = app
        .post("/admin/columns/traces")
        .acting_as(&admin)
        .with_cookies_from(&page)
        .header("Referer", "/admin/requests")
        .form([
            ("offered[]", "uri"),
            ("offered[]", "status"),
            ("offered[]", "took_ms"),
            ("shown[]", "uri"),
            ("shown[]", "took_ms"),
        ])
        .await;
    chosen.assert_redirect().assert_cookie_present("navis_columns_traces");
    let again = app
        .get("/admin/requests")
        .acting_as(&admin)
        .with_cookies_from(&chosen)
        .await;
    again.assert_see("data-col=\"status\" data-align=\"end\" data-user-hidden");

    app.post("/admin/columns/nothing")
        .acting_as(&admin)
        .with_cookies_from(&page)
        .form([("reset", "1")])
        .await
        .assert_not_found();
}

#[tokio::test]
async fn the_rows_download_as_the_address_finds_them() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let file = app.get("/admin/requests/export?status=500..").acting_as(&admin).await;
    file.assert_ok().assert_header_contains("content-type", "text/csv");
    let text = file.text();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines[0].ends_with("Uri,Status,Took ms"), "{text}");
    assert_eq!(&lines[1..], ["/orders/3,500,30", "/orders/6,500,60"]);
    // A table that doesn't offer it.
    app.get("/admin/feed/export").acting_as(&admin).await.assert_not_found();
}

#[tokio::test]
async fn the_list_opens_as_its_user_left_it() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.remember_lists(true)).await.unwrap();
    let first = app.panel_as(&admin).visit::<requests>().await;
    first.assert_ok();
    let left = "/admin/requests?search=orders&status=200..299&sort=-status&per_page=3";
    let page = app.get(left).acting_as(&admin).with_cookies_from(&first).await;
    page.assert_ok().assert_session_present("navis.lists");
    let again = app
        .get("/admin/requests")
        .acting_as(&admin)
        .with_cookies_from(&page)
        .await;
    again.assert_redirect_to(left);
}

#[tokio::test]
async fn a_failing_read_shows_on_the_page_without_its_details() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    let page = app.panel_as(&admin).visit::<outage>().await;
    page.assert_ok()
        .assert_see("This could not be loaded.")
        .assert_dont_see("10.0.0.7");
}

#[tokio::test]
async fn a_page_of_a_record_a_resource_or_a_key_lists_the_rows_at_its_own_address() {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await.unwrap();
    products(&app, 1).await.unwrap();
    for page in [
        "/admin/products/1/traffic",
        "/admin/products/all-traffic",
        "/admin/service/billing",
    ] {
        let all = app.get(page).acting_as(&admin).await;
        all.assert_ok().assert_see(&format!("{page}/export"));
        assert_eq!(shown(&all).len(), 7, "{page}");

        let failed = app.get(format!("{page}?status=500..599")).acting_as(&admin).await;
        assert_eq!(shown(&failed), ["/orders/3", "/orders/6"], "{page}");
        failed.assert_see(&format!("{page}?status=500..599"));

        let file = app.get(format!("{page}/export?status=500..")).acting_as(&admin).await;
        file.assert_ok().assert_header_contains("content-type", "text/csv");
        assert_eq!(file.text().lines().count(), 3, "{page}");
    }
    app.get("/admin/products/9/traffic/export")
        .acting_as(&admin)
        .await
        .assert_not_found();
}

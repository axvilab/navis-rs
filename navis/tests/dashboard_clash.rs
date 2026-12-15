//! A panel has one dashboard. In a binary of its own: the pages below break every app built here.

mod support;

use navis::{Page, PageContext};
use support::{User, sqlite};

#[navis::page(dashboard)]
async fn home(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Home"))
}

#[navis::page(dashboard)]
async fn overview(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Overview"))
}

#[tokio::test]
#[should_panic(expected = "are both the dashboard; keep `#[navis::page(dashboard)]` on one of them")]
async fn two_dashboards_stop_the_application() {
    let _ = support::app(sqlite()).await;
}

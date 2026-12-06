//! A resource whose address is one of the panel's own pages would hide that page, so the
//! application doesn't start. In a binary of its own: the resource below breaks every app built
//! here.

mod support;

use navis::Resource;
use support::{Product, sqlite};

pub struct Columns;

#[navis::resource]
impl Resource for Columns {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("columns");
}

#[tokio::test]
#[should_panic(expected = "has the address `columns`, which is the panel's own page; give it another `SLUG`")]
async fn a_slug_of_the_panels_own_page_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

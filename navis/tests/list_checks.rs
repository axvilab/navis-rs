//! A list the resource's attribute doesn't name would never be written, so the application doesn't
//! start. In a binary of its own: the resource below breaks every app built here.

mod support;

use navis::Resource;
use support::{Bundle, sqlite};

#[laravel::input(fills = Bundle)]
#[validate(anyone)]
pub struct StoreBundle {
    pub name: String,
    #[fill(skip)]
    pub tags: Vec<String>,
}

pub struct Bundles;

#[navis::resource(input = StoreBundle)]
impl Resource for Bundles {
    type Model = Bundle;
}

#[tokio::test]
#[should_panic(
    expected = "`tags` of `Bundles`'s input is a list or map; give it `#[fill(skip)]` and name it in the attribute: `json(tags)`"
)]
async fn an_unnamed_list_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

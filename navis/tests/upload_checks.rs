//! A file field the resource's attribute doesn't name would lose its files without a word, so the
//! application doesn't start. In a binary of its own: the resource below breaks every app built here.

mod support;

use laravel::http::UploadedFile;
use navis::Resource;
use support::{Product, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    pub name: String,
    #[fill(skip)]
    pub photo: Option<UploadedFile>,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;
}

#[tokio::test]
#[should_panic(expected = "`photo` of `Products`'s input is a file field; name it in the attribute: `files(photo)`")]
async fn an_unnamed_file_field_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

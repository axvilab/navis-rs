// A page of one record belongs to a resource.
use laravel::model::model;
use navis::{Page, RecordContext};

#[model]
pub struct User {
    pub id: i64,
}

#[model]
pub struct Product {
    pub id: i64,
}

#[navis::page(slug = "stock")]
async fn stock(cx: RecordContext<User, Product>) -> navis::Result<Page> {
    Ok(Page::new(cx.record().id.to_string()))
}

fn main() {}

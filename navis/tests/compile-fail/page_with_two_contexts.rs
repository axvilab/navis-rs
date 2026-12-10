// A page takes one context, not two.
use laravel::model::model;
use navis::{Page, PageContext};

#[model]
pub struct User {
    pub id: i64,
}

#[navis::page(slug = "report")]
async fn report(cx: PageContext<User>, again: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Report")))
}

fn main() {}

// Every argument of a page is an extractor, as a route handler's.
use laravel::model::model;
use navis::{Page, PageContext};

#[model]
pub struct User {
    pub id: i64,
}

pub struct Mailer;

#[navis::page(slug = "report")]
async fn report(cx: PageContext<User>, _mailer: Mailer) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Report")))
}

fn main() {}

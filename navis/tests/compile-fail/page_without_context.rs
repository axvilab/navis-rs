// A page takes a context: it decides the page's user type.
use laravel::model::model;
use laravel::prelude::Inject;
use navis::Page;

#[model]
pub struct User {
    pub id: i64,
}

pub struct Mailer;

#[navis::page(slug = "report")]
async fn report(_mailer: Inject<Mailer>) -> navis::Result<Page> {
    Ok(Page::new("Report"))
}

fn main() {}

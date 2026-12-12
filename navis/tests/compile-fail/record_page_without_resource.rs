// A page of one record belongs to a resource.
use laravel::model::model;
use navis::{Page, RecordContext};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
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

impl navis::PanelUser for User {
    fn name(&self) -> String {
        String::new()
    }
    fn email(&self) -> String {
        String::new()
    }
    fn can_access_panel(&self) -> bool {
        true
    }
}

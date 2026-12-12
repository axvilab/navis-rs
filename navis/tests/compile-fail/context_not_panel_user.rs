// A context names the panel's type of user, which implements `navis::PanelUser`.
use laravel::model::model;
use navis::{Page, PageContext};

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
    pub name: String,
}

#[model]
pub struct Customer {
    pub id: i64,
}

#[navis::page(slug = "report")]
async fn report(cx: PageContext<Customer>) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Report")))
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

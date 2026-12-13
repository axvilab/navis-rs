// A page's group is a `MenuGroup`, not a text kept in a constant.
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

const SALES: &str = "Sales";

#[navis::page(group = SALES)]
async fn reports(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Reports"))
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

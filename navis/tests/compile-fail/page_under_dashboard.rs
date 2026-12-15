// Nothing stands under the dashboard, the menu's first entry.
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

#[navis::page(dashboard)]
async fn home(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Today"))
}

#[navis::page(under = home)]
async fn log(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Log"))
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

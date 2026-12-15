// The dashboard is at the panel's own address and has its own place in the menu.
#![allow(dead_code, unused_imports)]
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

#[navis::page(dashboard, slug = "today")]
async fn home(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Today"))
}

#[navis::page(dashboard, label = "Today", sort = 2)]
async fn today(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Today"))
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

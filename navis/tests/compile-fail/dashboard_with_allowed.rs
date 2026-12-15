// Everyone who signs in lands on the dashboard, so it takes no `allowed`.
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

#[navis::page(dashboard, allowed = admins)]
async fn home(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Today"))
}

fn admins(_cx: &PageContext<User>) -> bool {
    true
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

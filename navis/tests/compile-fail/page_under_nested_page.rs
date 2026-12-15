// The menu is one level deep for pages too.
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

#[navis::page]
async fn reports(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Reports"))
}

#[navis::page(under = reports)]
async fn monthly(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Monthly"))
}

#[navis::page(under = monthly)]
async fn daily(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Daily"))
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

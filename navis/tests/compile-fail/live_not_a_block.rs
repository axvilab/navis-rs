// A live block's handler gives a block, or several: an action's answer is none.
use laravel::model::model;
use navis::block::Live;
use navis::{Done, Page, PageContext};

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
async fn today(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Today").add(Live::new(visitors)))
}

async fn visitors(_cx: PageContext<User>) -> navis::Result<Done> {
    Ok(Done::notice("Counted"))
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

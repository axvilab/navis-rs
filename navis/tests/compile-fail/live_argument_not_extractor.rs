// A live block's handler takes extractors: a service comes as `Inject<Counter>`.
use laravel::model::model;
use navis::block::{Live, Stat};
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

pub struct Counter;

#[navis::page]
async fn today(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Today").add(Live::new(visitors)))
}

async fn visitors(_counter: Counter) -> navis::Result<Stat> {
    Ok(Stat::new("Visitors", 128))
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

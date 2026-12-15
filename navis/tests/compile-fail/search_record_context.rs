// The panel's search is about no one record: its handler takes a page's context, not a record's.
use laravel::model::model;
use navis::{Panel, RecordContext};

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

fn panel() -> Panel<User> {
    Panel::new().search_using(async |_cx: RecordContext<User, Product>| Ok(Vec::new()))
}

fn main() {
    let _ = panel();
}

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

// A page's form runs one handler.
#![allow(dead_code, unused_imports)]
use laravel::model::model;
use navis::{Done, InputForm, Page, PageContext};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Message {
    pub subject: String,
    pub body: String,
}

fn main() {
    let _ = InputForm::new()
        .run(async |_: PageContext<User>, _: Message| Ok(Done::notice("Sent")))
        .run(async |_: PageContext<User>, _: Message| Ok(Done::notice("Sent again")));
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

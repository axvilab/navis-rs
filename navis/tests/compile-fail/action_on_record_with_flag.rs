// `.on_record()` takes no flag: leave the call out where it was `false`.
#![allow(unused_imports)]
use laravel::model::model;
use navis::{Action, Actions, Done, Filled, PageContext, Permission, RecordContext, Shown, Values};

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

fn main() {
    let _ = Action::<Product>::new("Archive")
        .on_record(false)
        .run(async |_: RecordContext<User, Product>| Ok(Done::notice("Archived")));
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

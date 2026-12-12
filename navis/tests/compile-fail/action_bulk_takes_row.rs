// A bulk action runs with `.run_many(..)`; one given `.run(..)` is a row action.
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

fn actions(actions: Actions<Product>) -> Actions<Product> {
    actions.bulk(Action::new("Archive").run(async |_: RecordContext<User, Product>| Ok(Done::notice("Archived"))))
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

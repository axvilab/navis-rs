// `.policy_for_new(..)` is about the form for a new record, where only a field's action runs.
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

pub struct ProductPolicy;

#[laravel::auth::policy]
impl ProductPolicy {
    pub fn archive(_user: &User, _product: &Product) -> bool {
        true
    }
    pub fn suggest(_user: &User) -> bool {
        true
    }
}

fn main() {
    let _ = Action::<Product>::new("Archive")
        .run(async |_: RecordContext<User, Product>| Ok(Done::notice("Archived")))
        .policy_for_new(ProductPolicy::suggest);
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

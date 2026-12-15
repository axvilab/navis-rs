// The menu is one level deep: an entry can't stand under one that is itself under another.
use laravel::model::model;
use navis::{MenuParent, Resource};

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

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Product;
}

pub struct Refunds;

#[navis::resource]
impl Resource for Refunds {
    type Model = Product;
    const UNDER: Option<MenuParent> = Some(MenuParent::resource::<Orders>());
}

pub struct Claims;

#[navis::resource]
impl Resource for Claims {
    type Model = Product;
    const UNDER: Option<MenuParent> = Some(MenuParent::resource::<Refunds>());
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

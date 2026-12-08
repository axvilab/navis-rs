// A resource's policy says who may read a record on its own page.
use laravel::auth::{Authenticatable, RememberToken, policy};
use laravel::hash::PasswordHash;
use laravel::model::model;
use navis::Resource;

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub is_admin: bool,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

pub struct ProductPolicy;

#[policy]
impl ProductPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin
    }
    pub fn create(user: &User) -> bool {
        user.is_admin
    }
    pub fn update(user: &User, _product: &Product) -> bool {
        user.is_admin
    }
    pub fn delete(user: &User, _product: &Product) -> bool {
        user.is_admin
    }
}

pub struct Products;

#[navis::resource(policy = ProductPolicy)]
impl Resource for Products {
    type Model = Product;
}

fn main() {}

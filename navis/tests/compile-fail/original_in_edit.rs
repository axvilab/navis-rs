// A copy starts only the form for a new record: `edit` takes no `Original`.
use laravel::model::model;
use navis::{Original, RecordContext, Resource};
use serde::Serialize;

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

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct ProductInput {
    pub name: String,
}

pub struct Products;

#[navis::resource(input = ProductInput)]
impl Resource for Products {
    type Model = Product;

    async fn edit(cx: RecordContext<User, Product>, _original: Original<Product>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({ "name": cx.record().name }))
    }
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

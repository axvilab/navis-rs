// A record's page of products holds a product: its blocks' context names the resource's model.
use laravel::model::model;
use navis::{RecordContext, Resource, Screens};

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

#[model]
pub struct Customer {
    pub id: i64,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn screens(screens: Screens<Product>) -> Screens<Product> {
        screens.record(|record| record.aside_using(async |_cx: RecordContext<User, Customer>| Ok(Vec::new())))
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

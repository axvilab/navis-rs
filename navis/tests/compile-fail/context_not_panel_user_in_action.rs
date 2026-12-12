// An action's closure names the panel's type of user in its context, which implements `navis::PanelUser`.
use laravel::model::model;
use navis::{Action, Done, PageContext};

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

fn main() {
    let _ = Action::<Product>::new("archive")
        .run_many(async |_cx: PageContext<Customer>, _products: Vec<Product>| Ok(Done::notice("Archived")));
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

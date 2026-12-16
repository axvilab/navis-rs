// An action's name runs on a record of its own resource.
use laravel::Application;
use laravel::model::model;
use navis::testing::PanelTesting;
use navis::{ActionName, Resource};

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
pub struct Order {
    pub id: i64,
    pub number: String,
    pub note: Option<String>,
}

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
}

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;
}

const REFUND: ActionName<Orders> = ActionName::new("refund");

fn main() {}

pub async fn test(app: Application, user: User, customer: Customer) {
    let _ = app.panel_as(&user).run(REFUND, &customer);
}

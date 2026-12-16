// A filter takes values of its column's type.
use laravel::Application;
use laravel::model::model;
use navis::testing::PanelTesting;
use navis::Resource;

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

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;
}

fn main() {}

pub async fn test(app: Application, user: User) {
    let _ = app.panel_as(&user).list::<Orders>().filter(Order::number, [7_i64]);
}

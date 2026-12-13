// `is` names one of the parent's own relations.
use laravel::model::{HasMany, model};
use navis::{Action, Done, Parent, RecordContext};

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
pub struct Customer {
    pub id: i64,
    #[has_many]
    pub orders: HasMany<Order>,
}

#[model]
pub struct Order {
    pub id: i64,
    pub customer_id: i64,
    #[has_many]
    pub lines: HasMany<Line>,
}

#[model]
pub struct Line {
    pub id: i64,
    pub order_id: i64,
}

fn main() {
    let _ = Action::<Order>::new("refund").run(async |_cx: RecordContext<User, Order>, customer: Parent<Customer>| {
        let _ = customer.lists(Order::lines);
        Ok(Done::notice("Refunded"))
    });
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

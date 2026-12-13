// A page answers the same wherever it is opened from: it takes no parent of a related list.
use laravel::model::{HasMany, model};
use navis::{Page, PageContext, Parent};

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
    pub name: String,
    #[has_many]
    pub orders: HasMany<Order>,
}

#[model]
pub struct Order {
    pub id: i64,
    pub customer_id: i64,
}

#[navis::page]
async fn report(cx: PageContext<User>, _customer: Parent<Customer>) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Report")))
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

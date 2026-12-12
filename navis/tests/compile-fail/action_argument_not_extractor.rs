// Every argument of an action's closure is an extractor, as a route handler's, but the input
// struct last.
use laravel::model::model;
use navis::{Action, Done, RecordContext};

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

pub struct Mailer;

fn main() {
    let _ = Action::<Product>::new("Restock")
        .run(async |_cx: RecordContext<User, Product>, _mailer: Mailer| Ok(Done::notice("Restocked")));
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

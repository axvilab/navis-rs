// An action's `allowed` is about one record: it takes the record's context, as a record page's does.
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

fn main() {
    let _ = Action::<Product>::new("restock")
        .allowed(|cx: &PageContext<User>| cx.user().id > 0)
        .run(async || Ok(Done::notice("Restocked")));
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

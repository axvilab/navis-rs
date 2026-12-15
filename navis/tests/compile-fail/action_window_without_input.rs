// An action that asks for nothing opens no window of its own: its question is the panel's.
#![allow(dead_code)]
use laravel::model::model;
use navis::{Action, Done, RecordContext, Window};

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

#[laravel::input]
#[validate(anyone)]
pub struct Restock {
    pub quantity: i64,
}

fn main() {
    let _ = Action::<Product>::new("archive")
        .confirm("Archive :title?")
        .run(async |_: RecordContext<User, Product>| Ok(Done::notice("Archived")))
        .window(Window::new());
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

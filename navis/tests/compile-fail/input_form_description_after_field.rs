// A description is a section's, right after it; a field takes `.helper(..)`.
#![allow(dead_code, unused_imports)]
use laravel::model::model;
use navis::block::Block;
use navis::{Columns, Done, InputForm, PageContext};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Message {
    pub subject: String,
    pub body: String,
    pub copies: i64,
}

async fn send(_cx: PageContext<User>, _message: Message) -> navis::Result<Done> {
    Ok(Done::notice("Sent"))
}

fn main() {
    let _ = Block::from(InputForm::new().run(send).field(Message::subject).description("What it is about"));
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

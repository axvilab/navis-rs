// A field kind for whole numbers, on a page form's field of text.
#![allow(dead_code, unused_imports)]
use laravel::model::model;
use navis::kind::{Control, FieldContext, FieldKind};
use navis::{Done, InputForm, Page, PageContext};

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
}

pub struct Stars;

impl<T: navis::WholeNumber> FieldKind<T> for Stars {
    fn control(&self, _cx: &FieldContext<'_>) -> Control {
        Control::number()
    }
}

fn main() {
    let _ = InputForm::new()
        .run(async |_: PageContext<User>, _: Message| Ok(Done::notice("Sent")))
        .field(Message::subject)
        .kind(Stars);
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

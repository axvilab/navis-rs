// A field named by its text is deprecated: `#[derive(navis::Fields)]` names it with its type.
#![deny(deprecated)]
#![allow(dead_code)]
use laravel::model::model;
use navis::{Action, Done, RecordContext, Values};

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
    pub note: Option<String>,
}

fn main() {
    let _ = Action::<Product>::new("Restock")
        .run(async |_cx: RecordContext<User, Product>, _restock: Restock| Ok(Done::notice("Restocked")))
        .form(|form| form.field_named("note"));
    let _ = Action::<Product>::new("Suggest").run_form(async |_: Option<Product>, form: Values<Product>| {
        let _ = form.text_named("note");
        Ok(Done::notice("Suggested"))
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

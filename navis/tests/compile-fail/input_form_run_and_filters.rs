// A page's form runs a handler or filters the page, not both.
#![allow(dead_code, unused_imports)]
use laravel::model::model;
use navis::{Done, InputForm, PageContext};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

#[laravel::query]
#[derive(serde::Serialize, navis::Fields)]
pub struct Found {
    #[default]
    pub city: String,
}

async fn keep(_cx: PageContext<User>, _input: Note) -> navis::Result<Done> {
    Ok(Done::notice("Kept"))
}

#[laravel::input]
#[validate(anyone)]
#[derive(serde::Serialize)]
pub struct Note {
    pub note: String,
}

fn filters_and_run(chosen: &Found) {
    let _ = InputForm::new()
        .filters(chosen)
        .run(async |_: PageContext<User>, _: Found| Ok(Done::notice("Kept")));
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

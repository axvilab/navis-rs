// `submit = ..` on a page is deprecated: the form carries its handler, `.run(save)`.
#![deny(deprecated)]
use laravel::model::model;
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
pub struct Settings {
    pub site_name: String,
}

#[navis::page(slug = "settings", submit = save)]
async fn settings(cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Settings")).add(InputForm::<Settings>::new()))
}

async fn save(_cx: PageContext<User>, _input: Settings) -> navis::Result<Done> {
    Ok(Done::notice("Saved"))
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

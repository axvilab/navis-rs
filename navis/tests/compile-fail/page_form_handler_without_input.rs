// A page form's handler takes the form's input struct last: the form's fields are its fields.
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

#[navis::page(slug = "settings")]
async fn settings(cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Settings")).add(InputForm::new().run(save)))
}

async fn save(_cx: PageContext<User>) -> navis::Result<Done> {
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

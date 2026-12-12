// Every argument of a page is an extractor, as a route handler's.
use laravel::model::model;
use navis::{Page, PageContext};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

pub struct Mailer;

#[navis::page(slug = "report")]
async fn report(cx: PageContext<User>, _mailer: Mailer) -> navis::Result<Page> {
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

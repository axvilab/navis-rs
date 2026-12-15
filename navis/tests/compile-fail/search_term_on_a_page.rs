// What was typed in the panel's search is there for its own handlers only, not for a page.
use laravel::model::model;
use navis::{Page, PageContext, SearchTerm};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

#[navis::page]
async fn reports(_cx: PageContext<User>, term: SearchTerm) -> navis::Result<Page> {
    Ok(Page::new(term.to_string()))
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

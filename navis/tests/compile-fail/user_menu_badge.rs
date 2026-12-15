// An entry of the user menu takes no badge.
use laravel::model::model;
use navis::{MenuItem, PageContext, Panel};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

fn main() {
    let _ = Panel::<User>::new().user_menu([
        MenuItem::link("Queue", "/horizon").badge_using(async |_cx: PageContext<User>| Ok(None)),
    ]);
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

// Who gets an entry is asked about the panel's own type of user.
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

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct Admin {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

impl navis::PanelUser for Admin {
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

fn main() {
    let _ = Panel::<User>::new().menu([
        MenuItem::link("Queue", "/horizon").allowed(|cx: &PageContext<Admin>| cx.user().id == 1),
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

// The user menu has no groups: its entries stand in the order written.
use laravel::model::model;
use navis::{MenuGroup, MenuItem, Panel};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

const SYSTEM: MenuGroup = MenuGroup::new("System");

fn main() {
    let _ = Panel::<User>::new().user_menu([MenuItem::link("Queue", "/horizon").group(SYSTEM)]);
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

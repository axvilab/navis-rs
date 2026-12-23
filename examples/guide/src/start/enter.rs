use crate::user::User;

use navis::PanelUser;

impl PanelUser for User {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn email(&self) -> String {
        self.email.clone()
    }

    fn can_access_panel(&self) -> bool {
        self.email.ends_with("@example.com")
    }
}

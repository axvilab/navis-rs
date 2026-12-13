// A panel verifies the email address only of a user type that derives `MustVerifyEmail`.
#![allow(dead_code)]
use laravel::model::model;
use navis::Panel;

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    pub email: String,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

impl navis::PanelUser for User {
    fn name(&self) -> String {
        String::new()
    }
    fn email(&self) -> String {
        self.email.clone()
    }
    fn can_access_panel(&self) -> bool {
        true
    }
}

fn main() {
    let _ = Panel::<User>::new().email_verification();
}

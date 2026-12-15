// `make_user` makes a user of the panel, not a record of another model.
use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::{create, model};
use navis::{NewUser, Panel};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
}

impl navis::PanelUser for User {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn email(&self) -> String {
        self.email.clone()
    }
    fn can_access_panel(&self) -> bool {
        true
    }
}

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
}

fn main() {
    let _ = Panel::<User>::new().make_user(async |new: NewUser| create!(Customer { name: new.name }).await);
}

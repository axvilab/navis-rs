//! A plugin named as its crate. It also makes the suite build, not only check, which is when a
//! plugin's `NAME` is looked at.
use laravel::auth::{Authenticatable, RememberToken};
use laravel::foundation::ServiceProvider;
use laravel::hash::PasswordHash;
use laravel::model::model;
use navis::{Extension, Panel, PanelUser, Plugin};

macro_rules! user {
    ($name:ident) => {
        #[model]
        #[derive(Authenticatable)]
        pub struct $name {
            pub id: i64,
            #[serde(skip)]
            pub password: PasswordHash,
            #[serde(skip)]
            pub remember_token: Option<RememberToken>,
        }
        impl PanelUser for $name {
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
    };
}
user!(User);

pub struct Audit;
impl ServiceProvider for Audit {}
impl<U: PanelUser> Plugin<U> for Audit {
    const NAME: &'static str = "navis-audit";

    fn extend(&self, panel: Extension<U>) -> Extension<U> {
        panel
    }
}

fn main() {
    let _ = Panel::<User>::new().plugin(Audit);
}

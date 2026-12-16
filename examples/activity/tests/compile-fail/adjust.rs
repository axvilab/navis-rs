//! Changes to a resource that its panel or its model can't have.
use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::model;
use navis::{Operation, PageContext, Panel, PanelUser};
use navis_activity::{Activities, Activity};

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
user!(Officer);

async fn officers(_cx: &PageContext<Officer>, _operation: Operation<'_, Activity>) -> bool {
    true
}

fn main() {
    let _ = Panel::<User>::new().adjust::<Activities<Officer>>(|log| log.label("Audit"));
    let _ = Panel::<User>::new().adjust::<Activities<User>>(|log| log.table(|table| table.column(User::id)));
    let _ = Panel::<User>::new().adjust::<Activities<User>>(|log| log.allowed(officers));
}

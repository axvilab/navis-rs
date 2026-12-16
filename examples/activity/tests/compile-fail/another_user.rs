//! A plugin, a resource and a page for another type of user than the panel's.
use laravel::auth::{Authenticatable, RememberToken};
use laravel::foundation::ServiceProvider;
use laravel::hash::PasswordHash;
use laravel::model::model;
use navis::{Extension, Operation, Page, PageContext, Panel, PanelUser, Plugin, Resource};
use navis_activity::{Activities, Activity, ActivityLog};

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

pub struct ForOfficers;
impl ServiceProvider for ForOfficers {}
impl Plugin<Officer> for ForOfficers {
    const NAME: &'static str = "for-officers";
    fn extend(&self, panel: Extension<Officer>) -> Extension<Officer> {
        panel
            .resource::<Activities<User>>()
            .resource::<Logs>()
            .page::<reports>()
    }
}

pub struct Logs;
#[navis::resource(plugin)]
impl Resource for Logs {
    type Model = Activity;
    async fn allowed(_cx: &PageContext<User>, _operation: Operation<'_, Activity>) -> bool {
        true
    }
}

#[navis::page(plugin)]
async fn reports(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Reports"))
}

fn main() {
    let _ = Panel::<User>::new().plugin(ForOfficers);
    let _ = Panel::<User>::new().plugin(ActivityLog::<Officer>::new());
}

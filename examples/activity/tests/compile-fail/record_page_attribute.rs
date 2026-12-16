//! What a page for records of any resource doesn't take.
use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::model;
use navis::{AnyRecord, Page, PageContext, PanelUser};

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

#[navis::page(plugin, resource = Activities<User>)]
async fn of_one(_cx: PageContext<User>, _record: AnyRecord) -> navis::Result<Page> {
    Ok(Page::new("Of one"))
}

#[navis::page(plugin, resource = Activities<User>)]
async fn of_both(_cx: RecordContext<User, Activity>, _record: AnyRecord) -> navis::Result<Page> {
    Ok(Page::new("Of both"))
}

#[navis::page(plugin, sort = 1)]
async fn in_the_menu(_cx: PageContext<User>, _record: AnyRecord) -> navis::Result<Page> {
    Ok(Page::new("In the menu"))
}

#[navis::page(plugin, slug = "edit")]
async fn at_the_panels_own(_cx: PageContext<User>, _record: AnyRecord) -> navis::Result<Page> {
    Ok(Page::new("At the panel's own"))
}

#[navis::page(plugin, allowed = may_open)]
async fn with_rule(_cx: PageContext<User>, _record: AnyRecord) -> navis::Result<Page> {
    Ok(Page::new("With a rule"))
}

fn may_open(_cx: &PageContext<User>) -> bool {
    true
}

fn main() {}

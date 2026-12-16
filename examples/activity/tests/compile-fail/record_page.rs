//! A page for records of any resource and any other page, each added as the other, and one for
//! another type of user.
use laravel::auth::{Authenticatable, RememberToken};
use laravel::foundation::ServiceProvider;
use laravel::hash::PasswordHash;
use laravel::model::model;
use navis::{AnyRecord, Extension, Page, PageContext, PanelUser, Plugin, Records};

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

pub struct Mixed;
impl ServiceProvider for Mixed {}
impl Plugin<User> for Mixed {
    const NAME: &'static str = "mixed";
    fn extend(&self, panel: Extension<User>) -> Extension<User> {
        panel
            .page::<history>()
            .record_page::<reports>(Records::every())
            .record_page::<rounds>(Records::every())
    }
}

#[navis::page(plugin)]
async fn history(_cx: PageContext<User>, _record: AnyRecord) -> navis::Result<Page> {
    Ok(Page::new("History"))
}

#[navis::page(plugin)]
async fn reports(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Reports"))
}

#[navis::page(plugin)]
async fn rounds(_cx: PageContext<Officer>, _record: AnyRecord) -> navis::Result<Page> {
    Ok(Page::new("Rounds"))
}

fn main() {}

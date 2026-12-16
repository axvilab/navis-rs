//! What a tenancy package would ask of the user: a bound of the plugin's own, on a resource and a
//! page. That it compiles is the test.
use std::marker::PhantomData;

use laravel::db::Builder;
use laravel::foundation::ServiceProvider;
use navis::{Extension, MenuParent, Page, PageContext, PanelUser, Plugin, Resource};
use navis_activity::Activity;

pub trait InCompany {
    fn company(&self) -> i64;
}

pub struct Documents<U>(PhantomData<fn() -> U>);

#[navis::resource(plugin)]
impl<U> Resource for Documents<U>
where
    U: PanelUser + InCompany,
{
    type Model = Activity;
    const UNDER: Option<MenuParent> = Some(MenuParent::page::<company>());

    fn query(query: Builder<Activity>, user: &U) -> Builder<Activity> {
        query.filter(Activity::subject_id.eq(user.company()))
    }
}

#[navis::page(plugin)]
async fn company<U>(cx: PageContext<U>) -> navis::Result<Page>
where
    U: PanelUser + InCompany,
{
    Ok(Page::new(format!("Company {}", cx.user().company())))
}

pub struct Companies;

impl ServiceProvider for Companies {}

impl<U: PanelUser + InCompany> Plugin<U> for Companies {
    const NAME: &'static str = "companies";

    fn extend(&self, panel: Extension<U>) -> Extension<U> {
        panel.resource::<Documents<U>>().page::<company>()
    }
}

#[test]
fn a_plugin_asks_more_of_the_user() {}

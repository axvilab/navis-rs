// Menu groups are constants, defined once and named by path from resources and pages.
use laravel::model::model;
use navis::{MenuGroup, Page, PageContext, Resource};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

mod admin {
    use navis::{Icon, MenuGroup};

    pub const CATALOG: MenuGroup = MenuGroup::new("Catalog").icon(Icon::Package).sort(-1);
    pub const SALES: MenuGroup = MenuGroup::new("Sales");
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
    const GROUP: Option<MenuGroup> = Some(admin::CATALOG);
}

#[navis::page(group = admin::CATALOG, sort = 1)]
async fn stock(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Stock"))
}

#[navis::page(group = admin::SALES)]
async fn reports(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Reports"))
}

/// The old heading in quotes still compiles, with a warning the function may quiet.
#[allow(deprecated)]
#[navis::page(group = "Sales")]
async fn archive(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Archive"))
}

fn main() {}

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

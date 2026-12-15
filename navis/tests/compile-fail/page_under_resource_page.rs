// A resource's own page isn't in the menu, so nothing stands under it.
use laravel::model::model;
use navis::{Page, PageContext, Resource};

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

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
}

#[navis::page(resource = Products)]
async fn import(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Import"))
}

#[navis::page(under = import)]
async fn log(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Log"))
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

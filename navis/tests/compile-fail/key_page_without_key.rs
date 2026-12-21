// A page with a key in its address is linked to with its key: `url::page_for`, not `url::page`.
use laravel::model::model;
use laravel::routing::Params;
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

#[navis::page]
async fn trace(_cx: PageContext<User>, Params(id): Params<String>) -> navis::Result<Page> {
    Ok(Page::new(id))
}

fn link() -> navis::PanelAddress {
    navis::url::page::<trace>()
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

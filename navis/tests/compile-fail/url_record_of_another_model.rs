// A record of another model has no address among the products.
use laravel::model::model;
use navis::{Page, PageContext, RecordContext, Resource, url};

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
}

#[model]
pub struct Order {
    pub id: i64,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
}

#[navis::page]
async fn reports(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Reports"))
}

#[navis::page(resource = Products)]
async fn stock(_cx: RecordContext<User, Product>) -> navis::Result<Page> {
    Ok(Page::new("Stock"))
}

fn links(order: &Order) {
    let _ = url::record::<Products>(order);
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

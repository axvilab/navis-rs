// A record's page's `allowed` takes the record's context, as the page does.
use laravel::model::model;
use navis::{Page, PageContext, RecordContext, Resource};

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

#[navis::page(resource = Products, slug = "stock", allowed = admins)]
async fn stock(cx: RecordContext<User, Product>) -> navis::Result<Page> {
    Ok(Page::new(cx.record().name.clone()))
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().id > 0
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

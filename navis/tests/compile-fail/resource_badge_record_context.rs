// A resource's badge stands beside it in the menu, about no record: it takes a page's context.
use laravel::model::model;
use navis::block::Badge;
use navis::{RecordContext, Resource};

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

    async fn badge(cx: RecordContext<User, Product>) -> navis::Result<Option<Badge>> {
        Ok(Some(Badge::new(cx.record().name.clone())))
    }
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

// Addresses the attributes accept, and the ones they make from a name.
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
}

pub struct OrderItems;

#[navis::resource]
impl Resource for OrderItems {
    type Model = Product;
}

pub struct Spares;

#[navis::resource]
impl Resource for Spares {
    type Model = Product;
    const SLUG: Option<&'static str> = None;
}

pub struct Catalog;

#[navis::resource]
impl Resource for Catalog {
    type Model = Product;
    const SLUG: Option<&'static str> = ::std::option::Option::Some("catalog_2026");
}

pub struct Shelf;

#[navis::resource]
impl Resource for Shelf {
    type Model = Product;
    // Free under the panel's path: only a resource's page may not be `edit`.
    const SLUG: Option<&'static str> = Some("edit");
}

#[navis::page]
async fn sales_report(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Sales"))
}

// Free under a resource: only the panel's path has a `login`.
#[navis::page(resource = OrderItems, slug = "login")]
async fn sign_ins(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Sign-ins"))
}

fn main() {
    assert_eq!(OrderItems::SLUG, Some("order-items"));
    assert_eq!(Spares::SLUG, Some("spares"));
    assert_eq!(Catalog::SLUG, Some("catalog_2026"));
    assert_eq!(Shelf::SLUG, Some("edit"));
}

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

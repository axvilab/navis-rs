//! A column's `allowed` written for another type of user than the panel's stops the application
//! at start: a resource never names the panel's type, so only the start can compare them. In a
//! binary of its own: the resource below breaks every app built here.

mod support;

use laravel::model::model;
use navis::{PageContext, PanelUser, Resource, Table};
use support::{Product, sqlite};

/// Another type of user than the panel's, `User`.
#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct Admin {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

impl PanelUser for Admin {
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

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .column(Product::price_cents)
            .allowed(|_: &PageContext<Admin>| true)
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the `allowed` of `Products`'s column `price_cents` is written for users of type `Admin`, but the panel's users are `User`"
)]
async fn an_allowed_of_another_type_of_user_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

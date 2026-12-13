//! A resource's screen whose blocks take a context of another type of user than the panel's
//! stops the application at start. In a binary of its own: the resource below breaks every app
//! built here.

mod support;

use laravel::model::model;
use navis::block::Text;
use navis::{PageContext, PanelUser, Resource, Screens};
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

    fn screens(screens: Screens<Product>) -> Screens<Product> {
        screens.list(|list| list.above_using(async |cx: PageContext<Admin>| Ok(vec![Text::new(cx.lang()).into()])))
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: `Products`'s `screens` is written for users of type `Admin`, but the panel's users are `User`"
)]
async fn a_screen_of_another_type_of_user_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

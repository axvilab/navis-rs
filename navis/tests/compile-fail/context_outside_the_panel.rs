// A context is the panel's: a route of the application's own can't take one.
use laravel::model::model;
use laravel::routing::Router;
use navis::PageContext;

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

async fn outside(cx: PageContext<User>) -> navis::Result<String> {
    Ok(cx.lang().to_owned())
}

fn web(route: &mut Router) {
    route.get("/outside", outside);
}

fn main() {
    let _ = web;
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

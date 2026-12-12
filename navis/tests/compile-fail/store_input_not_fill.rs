// A resource's `store` takes an input that fills its model.
use laravel::model::{CreateBuilder, model};
use navis::{PageContext, Resource};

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
pub struct Post {
    pub id: i64,
    pub title: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Search {
    pub title: String,
}

pub struct Posts;

#[navis::resource]
impl Resource for Posts {
    type Model = Post;

    async fn store(cx: PageContext<User>, input: &Search, create: CreateBuilder<Post>) -> navis::Result<Post> {
        create.await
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

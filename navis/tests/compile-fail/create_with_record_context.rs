// A resource's `create` starts the form of a new record, which has no record yet.
use laravel::model::model;
use navis::{RecordContext, Resource};
use serde::Serialize;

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

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct PostInput {
    pub title: String,
}

pub struct Posts;

#[navis::resource(input = PostInput)]
impl Resource for Posts {
    type Model = Post;

    async fn create(cx: RecordContext<User, Post>) -> navis::Result<impl Serialize> {
        Ok(cx.into_record())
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

// A resource's `edit` starts the form of one record: it takes a record's context.
use laravel::model::model;
use navis::{PageContext, Resource};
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

    async fn edit(cx: PageContext<User>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({ "title": "Draft" }))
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

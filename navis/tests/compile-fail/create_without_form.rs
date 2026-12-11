// A resource's `create` starts the form for a new record: the resource must have one.
use laravel::model::model;
use navis::{PageContext, Resource};
use serde::Serialize;

#[model]
pub struct User {
    pub id: i64,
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

#[navis::resource]
impl Resource for Posts {
    type Model = Post;

    async fn create(cx: PageContext<User>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({ "title": cx.user().id }))
    }
}

fn main() {}

// A resource's `create` starts the form of a new record, which has no record yet.
use laravel::model::model;
use navis::{RecordContext, Resource};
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

#[navis::resource(input = PostInput)]
impl Resource for Posts {
    type Model = Post;

    async fn create(cx: RecordContext<User, Post>) -> navis::Result<impl Serialize> {
        Ok(cx.into_record())
    }
}

fn main() {}

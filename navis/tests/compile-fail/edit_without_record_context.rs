// A resource's `edit` starts the form of one record: it takes a record's context.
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

#[navis::resource(input = PostInput)]
impl Resource for Posts {
    type Model = Post;

    async fn edit(cx: PageContext<User>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({ "title": "Draft" }))
    }
}

fn main() {}

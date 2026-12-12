// A resource's `update` is about one record: it takes a record's context.
use laravel::model::{UpdateBuilder, model};
use navis::{PageContext, Resource};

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
pub struct UpdatePost {
    pub title: String,
}

pub struct Posts;

#[navis::resource]
impl Resource for Posts {
    type Model = Post;

    async fn update(cx: PageContext<User>, input: &UpdatePost, update: UpdateBuilder<'_, Post>) -> navis::Result<()> {
        update.await
    }
}

fn main() {}

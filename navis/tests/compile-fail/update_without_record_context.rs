// A resource's `update` is about one record: it takes a record's context.
use laravel::model::{UpdateBuilder, model};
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

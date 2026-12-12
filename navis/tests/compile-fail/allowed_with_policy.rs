// Who may is said in one place: a policy, or the resource's `allowed`.
use laravel::model::model;
use navis::{Operation, PageContext, Resource};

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
    pub author_id: i64,
}

pub struct PostPolicy;

#[laravel::auth::policy]
impl PostPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _post: &Post) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn update(_user: &User, _post: &Post) -> bool {
        true
    }
    pub fn delete(_user: &User, _post: &Post) -> bool {
        true
    }
}

pub struct Posts;

#[navis::resource(policy = PostPolicy)]
impl Resource for Posts {
    type Model = Post;

    async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Post>) -> bool {
        match operation {
            Operation::Update(post) | Operation::Delete(post) => post.author_id == cx.user().id,
            Operation::ViewAny | Operation::View(_) | Operation::Create => true,
        }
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

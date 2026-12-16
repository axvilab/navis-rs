// A list fills its JSON column like any other field, so there is no `json(..)` to name it in.
use laravel::db::Json;
use laravel::model::model;

#[model]
pub struct Post {
    pub id: i64,
    pub tags: Json<Vec<String>>,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    pub tags: Vec<String>,
}

pub struct Posts;

#[navis::resource(input = StorePost, json(tags))]
impl navis::Resource for Posts {
    type Model = Post;
}

fn main() {}

//! A many-to-many's links are managed in one place: a resource whose form writes them
//! (`sync(..)`) can't also name a related list of them. In a binary of its own: the resource
//! below breaks every app built here.

mod support;

use laravel::model::{BelongsToMany, model};
use navis::{Relations, Resource};
use support::sqlite;

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag>,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    pub title: String,
    #[fill(skip)]
    pub tags: Vec<i64>,
}

pub struct Posts;

#[navis::resource(input = StorePost, sync(tags))]
impl Resource for Posts {
    type Model = Post;

    fn relations(relations: Relations<Post>) -> Relations<Post> {
        relations.list(Post::tags)
    }
}

pub struct Tags;

#[navis::resource]
impl Resource for Tags {
    type Model = Tag;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the related lists of `Post` name `tags`, whose links its form writes (`sync(tags)`); a relation's links are managed in one place: name it in `relations(..)` instead, and drop its field from the input"
)]
async fn a_list_of_links_the_form_writes_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

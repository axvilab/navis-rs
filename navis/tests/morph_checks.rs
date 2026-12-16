//! A morph-to whose resource can't work as written stops the application at start, saying why. In
//! a binary of its own: the resources below break the apps built here.
mod support;

use laravel::model::{MorphMany, MorphTo, MorphType, model, morph};
use laravel::validation::Sometimes;
use navis::{MorphKind, Relations, Resource};
use support::sqlite;

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    #[morph_many(Note::about)]
    pub notes: MorphMany<Note>,
    #[morph_many(Mark::about)]
    pub marks: MorphMany<Mark>,
}

#[morph]
pub enum About {
    Post(Post),
}

#[model]
pub struct Note {
    pub id: i64,
    pub body: String,
    pub about_type: MorphType<About>,
    pub about_id: i64,
    #[morph_to]
    pub about: MorphTo<About>,
}

#[model]
pub struct Mark {
    pub id: i64,
    pub name: String,
    pub about_type: MorphType<About>,
    pub about_id: i64,
    #[morph_to]
    pub about: MorphTo<About>,
}

pub struct Posts;

#[navis::resource(relations(notes, marks))]
impl Resource for Posts {
    type Model = Post;

    fn relations(relations: Relations<Post>) -> Relations<Post> {
        relations.list(Post::notes).detachable()
    }
}

#[laravel::input(fills = Note)]
#[validate(anyone)]
pub struct StoreNote {
    pub body: String,
    pub about_type: MorphKind<MorphType<About>>,
    pub about_id: i64,
}

pub struct Notes;

#[navis::resource(input = StoreNote, relations(about))]
impl Resource for Notes {
    type Model = Note;
}

#[laravel::input(fills = Mark)]
#[validate(anyone)]
pub struct StoreMark {
    pub name: String,
    pub about_id: Sometimes<i64>,
}

pub struct Marks;

#[navis::resource(input = StoreMark, relations(about))]
impl Resource for Marks {
    type Model = Mark;
}

#[tokio::test]
#[should_panic(
    expected = "the input of `Marks` has the field `about_id` but no `about_type`, and `Mark::about` needs both to name a record; add it, or leave both out"
)]
async fn one_column_of_two() {
    let _ = support::app(sqlite()).await;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the list `notes` of `Posts` says `.detachable()`, but a detached record has no parent, and `StoreNote::about_id` can't be empty; make it an `Option`, as the model's column is, or leave out `.detachable()`"
)]
async fn columns_that_are_never_empty() {
    let _ = support::app(sqlite()).await;
}

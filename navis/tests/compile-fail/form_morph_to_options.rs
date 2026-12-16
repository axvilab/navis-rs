// A morph-to's field picks among the records of several models: no one model's columns narrow or
// title them, no one form creates them, and what it holds isn't one value another field waits for.
#![allow(dead_code, unused_imports)]
use laravel::Enum;
use laravel::model::{BelongsTo, MorphTo, MorphType, model, morph};
use navis::{Complete, Form};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
pub enum Tone {
    Kind,
    Harsh,
}

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
}

#[morph]
pub enum Commentable {
    Post(Post),
}

#[model]
pub struct Comment {
    pub id: i64,
    pub tone: Tone,
    pub author_id: i64,
    #[belongs_to]
    pub author: BelongsTo<Post>,
    pub commentable_type: MorphType<Commentable>,
    pub commentable_id: i64,
    #[morph_to]
    pub commentable: MorphTo<Commentable>,
}

fn options(form: Form<Comment>) -> Form<Comment, impl Complete> {
    form.field(Comment::commentable).options(|posts| posts)
}

fn titles(form: Form<Comment>) -> Form<Comment, impl Complete> {
    form.field(Comment::commentable)
        .record_title(|post: &Post| post.title.clone())
}

fn creates(form: Form<Comment>) -> Form<Comment, impl Complete> {
    form.field(Comment::commentable).creatable(true)
}

fn edits(form: Form<Comment>) -> Form<Comment, impl Complete> {
    form.field(Comment::commentable).editable(true)
}

fn choices(form: Form<Comment>) -> Form<Comment, impl Complete> {
    form.field(Comment::commentable).radio()
}

fn waits(form: Form<Comment>) -> Form<Comment, impl Complete> {
    form.field(Comment::commentable)
        .options_for(Comment::author, |posts, _author: i64| posts)
}

fn waited_for(form: Form<Comment>) -> Form<Comment, impl Complete> {
    form.field(Comment::commentable)
        .field(Comment::author)
        .options_for(Comment::commentable, |posts, _commentable: i64| posts)
}

fn main() {}

// A morph-to's records are of several models: no one model's column says what its cell shows,
// nothing in the database orders or finds them, and there is one a row, so nothing to count.
#![allow(dead_code, unused_imports)]
use laravel::model::{MorphTo, MorphType, model, morph};
use navis::Table;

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
    pub commentable_type: MorphType<Commentable>,
    pub commentable_id: i64,
    #[morph_to]
    pub commentable: MorphTo<Commentable>,
}

fn show(table: Table<Comment>) -> Table<Comment, impl navis::Complete> {
    table.column(Comment::commentable).show(Post::title)
}

fn sortable(table: Table<Comment>) -> Table<Comment, impl navis::Complete> {
    table.column(Comment::commentable).sortable()
}

fn searchable(table: Table<Comment>) -> Table<Comment, impl navis::Complete> {
    table.column(Comment::commentable).searchable()
}

fn count(table: Table<Comment>) -> Table<Comment, impl navis::Complete> {
    table.column(Comment::commentable).count()
}

fn editable(table: Table<Comment>) -> Table<Comment, impl navis::Complete> {
    table.column(Comment::commentable).editable()
}

fn records(table: Table<Comment>) -> Table<Comment, impl navis::Complete> {
    table.filter(Comment::commentable).records()
}

fn group(table: Table<Comment>) -> Table<Comment, impl navis::Complete> {
    table.group_rows_by(Comment::commentable)
}

fn main() {}

//! A relation's column sorted by without a column of the related model to sort by stops the
//! application at start: a title is worked out in Rust, so the database can't sort by it. In a
//! binary of its own: the resource below breaks every app built here.

mod support;

use laravel::model::{BelongsTo, model};
use navis::{Resource, Table};
use support::{User, sqlite};

#[model]
pub struct Note {
    pub id: i64,
    pub user_id: i64,
    pub body: String,
    #[belongs_to(foreign_key = "user_id")]
    pub author: BelongsTo<User>,
}

pub struct Notes;

#[navis::resource(relations(author))]
impl Resource for Notes {
    type Model = Note;

    fn table(table: Table<Note>) -> Table<Note> {
        table.column(Note::body).column(Note::author).sortable()
    }
}

pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the table of `Note` sorts by `author`, which shows a title; name the column of `User` to sort by: `.show(..)`"
)]
async fn a_relation_sorted_by_its_title_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

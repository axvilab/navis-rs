//! A belongs-to's filter asked how many records a row has stops the application at start: a
//! row has one at most. In a binary of its own: the resource below breaks every app built here.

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
        table.column(Note::body).filter(Note::author).at_least()
    }
}

pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the table of `Note` sets `.at_least()` on its filter `author`, a belongs-to's, which picks the one record a row leads to; `.presence()`, `.records()` and `.at_least()` follow the filter of a has-many, a relation through others or a many-to-many"
)]
async fn a_belongs_to_filter_by_count_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

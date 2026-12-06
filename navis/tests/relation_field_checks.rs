//! A form that names a relation its resource doesn't list in `relations(..)` stops the
//! application at start. In a binary of its own: the resource below breaks every app built here.

mod support;

use laravel::model::{BelongsTo, model};
use navis::{Form, Resource};
use support::{User, sqlite};

#[model]
pub struct Note {
    pub id: i64,
    pub user_id: i64,
    pub body: String,
    #[belongs_to(foreign_key = "user_id")]
    pub author: BelongsTo<User>,
}

#[laravel::input(fills = Note)]
#[validate(anyone)]
pub struct StoreNote {
    pub body: String,
    pub user_id: i64,
}

pub struct Notes;

#[navis::resource(input = StoreNote)]
impl Resource for Notes {
    type Model = Note;

    fn form(form: Form<Note>) -> Form<Note> {
        form.field(Note::author)
    }
}

pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the form of `Note` names a relation its resource doesn't list; name it in the attribute: `relations(..)`"
)]
async fn an_unlisted_relation_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

//! An action's form edits its own input, not a record's relations, so naming a relation there
//! stops the application at start with a word on what to write instead. In a binary of its own:
//! the resource below breaks every app built here.

mod support;

use laravel::model::{BelongsTo, model};
use navis::{Action, Actions, Done, Resource};
use support::{User, sqlite};

#[model]
pub struct Note {
    pub id: i64,
    pub user_id: i64,
    #[belongs_to(foreign_key = "user_id")]
    pub author: BelongsTo<User>,
}

#[laravel::input]
#[validate(anyone)]
pub struct Handover {
    pub user_id: i64,
}

pub struct Notes;

#[navis::resource(relations(author))]
impl Resource for Notes {
    type Model = Note;

    fn actions(actions: Actions<Note>) -> Actions<Note> {
        actions.row(
            Action::new("Hand over")
                .input::<Handover>()
                .form(|form| form.field(Note::author))
                .run(async |_note: Note, _to: Handover| Ok(Done::notice("Handed over"))),
        )
    }
}

pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: an action's form on `Note` names a relation, which only a resource's own form picks from; name the input's field with `field_named(..)`"
)]
async fn a_relation_in_an_actions_form_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

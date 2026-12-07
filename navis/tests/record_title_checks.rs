//! A belongs-to's field names its records by the model the relation leads to, so titles written
//! for another model stop the application at start. In a binary of its own: the resource below
//! breaks every app built here.

mod support;

use laravel::model::{BelongsTo, model};
use navis::{Form, Resource};
use support::{Product, User, sqlite};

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

#[navis::resource(input = StoreNote, relations(author))]
impl Resource for Notes {
    type Model = Note;

    fn form(form: Form<Note>) -> Form<Note> {
        form.field(Note::author)
            .record_title(|product: &Product| product.name.clone())
    }
}

pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the form of `Note` gives `user_id` record titles of `Product`; its relation leads to `User`"
)]
async fn titles_of_another_model_stop_the_application() {
    let _ = support::app(sqlite()).await;
}

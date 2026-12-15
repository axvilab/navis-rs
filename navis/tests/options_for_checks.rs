//! A field given the key of another's record stops the application at start when that one holds
//! another column of the record: the closure would compare the wrong values. In a binary of its
//! own: the resource below breaks every app built here.

mod support;

use laravel::model::{BelongsTo, model};
use navis::{Form, Resource};
use support::{User, app, sqlite};

#[model]
pub struct Letter {
    pub id: i64,
    pub sender_email: String,
    pub reader_id: i64,
    #[belongs_to(foreign_key = "sender_email", owner_key = "email")]
    pub sender: BelongsTo<User>,
    #[belongs_to]
    pub reader: BelongsTo<User>,
}

#[laravel::input(fills = Letter)]
#[validate(anyone)]
pub struct StoreLetter {
    pub sender_email: String,
    pub reader_id: i64,
}

pub struct Letters;

#[navis::resource(input = StoreLetter, relations(sender(owner = User::email), reader))]
impl Resource for Letters {
    type Model = Letter;

    fn form(form: Form<Letter>) -> Form<Letter> {
        form.field(Letter::sender)
            .field(Letter::reader)
            .options_for(Letter::sender, |users, sender: i64| users.filter(User::id.ne(sender)))
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the form of `Letter` offers the options of `reader_id` for the key of the record `sender_email` picks, but `sender_email` holds another column (`owner = ..`); name the field by its column"
)]
async fn a_belongs_to_on_another_column_gives_no_key() {
    let _ = app(sqlite()).await;
}

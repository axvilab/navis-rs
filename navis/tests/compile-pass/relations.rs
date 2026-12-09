// A form names a column as it always did, and a listed belongs-to the same way; so does a
// record's page.
use laravel::model::{BelongsTo, model};
use navis::{Columns, Form, Place, RecordView, Resource};

#[model]
pub struct Author {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Note {
    pub id: i64,
    pub author_id: i64,
    pub body: String,
    #[belongs_to]
    pub author: BelongsTo<Author>,
}

#[laravel::input(fills = Note)]
#[validate(anyone)]
pub struct StoreNote {
    pub body: String,
    pub author_id: i64,
}

pub struct Notes;

#[navis::resource(input = StoreNote, relations(author(owner = Author::id)))]
impl Resource for Notes {
    type Model = Note;

    fn form(form: Form<Note>) -> Form<Note> {
        form.field(Note::body).label("Text").field(Note::author)
    }

    fn view(view: RecordView<Note>) -> RecordView<Note> {
        view.open_in(Place::Modal)
            .columns(Columns::One)
            .detail(Note::author)
            .section("Text")
            .detail(Note::body)
            .label("Text")
            .wide()
    }
}

pub struct Authors;

#[navis::resource]
impl Resource for Authors {
    type Model = Author;
}

fn main() {}

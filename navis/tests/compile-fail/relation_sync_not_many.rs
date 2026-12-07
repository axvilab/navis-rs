// Only a many-to-many has links a form writes.
use laravel::model::{BelongsTo, model};
use navis::Resource;

#[model]
pub struct Author {
    pub id: i64,
}

#[model]
pub struct Note {
    pub id: i64,
    pub author_id: i64,
    #[belongs_to]
    pub author: BelongsTo<Author>,
}

#[laravel::input(fills = Note)]
#[validate(anyone)]
pub struct StoreNote {
    pub author_id: i64,
    #[fill(skip)]
    pub author: Vec<i64>,
}

pub struct Notes;

#[navis::resource(input = StoreNote, sync(author))]
impl Resource for Notes {
    type Model = Note;
}

fn main() {}

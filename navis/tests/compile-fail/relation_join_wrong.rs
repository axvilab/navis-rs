// A many-to-many's join row is its own, not another one.
use laravel::model::{BelongsToMany, join_row, model};
use navis::Resource;

#[model]
pub struct Tag {
    pub id: i64,
}

#[join_row]
pub struct NoteTag {
    pub pinned: bool,
}

#[join_row]
pub struct Other {
    pub weight: i64,
}

#[model]
pub struct Note {
    pub id: i64,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag, NoteTag>,
}

#[laravel::input(fills = Note)]
#[validate(anyone)]
pub struct StoreNote {
    #[fill(skip)]
    pub tags: Vec<i64>,
}

pub struct Notes;

#[navis::resource(input = StoreNote, sync(tags(join = Other)))]
impl Resource for Notes {
    type Model = Note;
}

fn main() {}

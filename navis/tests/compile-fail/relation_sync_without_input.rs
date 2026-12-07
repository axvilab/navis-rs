// A form writes the links of a relation in `sync(..)`: without an input there is none.
use laravel::model::{BelongsToMany, model};
use navis::Resource;

#[model]
pub struct Tag {
    pub id: i64,
}

#[model]
pub struct Note {
    pub id: i64,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag>,
}

pub struct Notes;

#[navis::resource(sync(tags))]
impl Resource for Notes {
    type Model = Note;
}

fn main() {}

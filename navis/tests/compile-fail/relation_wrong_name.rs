// A relation is named by the model's own method, so a name the model doesn't have fails here.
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

pub struct Notes;

#[navis::resource(relations(autor))]
impl Resource for Notes {
    type Model = Note;
}

fn main() {}

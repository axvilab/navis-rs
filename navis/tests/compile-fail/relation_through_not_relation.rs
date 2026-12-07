// A relation through others names the model's relation it goes through first, not a column.
use laravel::model::{BelongsTo, HasMany, HasManyThrough, model};
use navis::Resource;

#[model]
pub struct Shelf {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub rows: HasMany<Row>,
    #[has_many_through(Shelf::rows, Row::books)]
    pub books: HasManyThrough<Book>,
}

#[model]
pub struct Row {
    pub id: i64,
    pub shelf_id: i64,
    #[belongs_to]
    pub shelf: BelongsTo<Shelf>,
    #[has_many]
    pub books: HasMany<Book>,
}

#[model]
pub struct Book {
    pub id: i64,
    pub row_id: i64,
}

pub struct Shelves;

#[navis::resource(relations(books(through = Shelf::name)))]
impl Resource for Shelves {
    type Model = Shelf;
}

fn main() {}

//! A relation through others creates nothing, so `.without_create()` on its list stops the
//! application at start: no type tells it apart from a has-many. In a binary of its own: the
//! resources below break every app built here.

mod support;

use laravel::model::{BelongsTo, HasMany, HasManyThrough, model};
use navis::{Relations, Resource};
use support::sqlite;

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
    #[belongs_to]
    pub row: BelongsTo<Row>,
}

pub struct Shelves;

#[navis::resource(relations(rows, books(through = Shelf::rows)))]
impl Resource for Shelves {
    type Model = Shelf;

    fn relations(relations: Relations<Shelf>) -> Relations<Shelf> {
        relations
            .list(Shelf::rows)
            .without_create()
            .list(Shelf::books)
            .without_create()
    }
}

pub struct Rows;

#[navis::resource(relations(shelf, books))]
impl Resource for Rows {
    type Model = Row;
}

pub struct Books;

#[navis::resource(relations(row))]
impl Resource for Books {
    type Model = Book;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the related lists of `Shelf` say `.without_create()` after `books`, which goes through others and creates nothing; leave it out"
)]
async fn a_through_list_without_create_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

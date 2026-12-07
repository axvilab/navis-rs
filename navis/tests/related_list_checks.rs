//! A related list that creates records needs the related form to hold the column that ties a
//! new record to its parent; a list named without one stops the application at start. In a
//! binary of its own: the resources below break every app built here.

mod support;

use laravel::model::{BelongsTo, HasMany, model};
use navis::{Relations, Resource};
use support::sqlite;

#[model]
pub struct Shelf {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub books: HasMany<Book>,
}

#[model]
pub struct Book {
    pub id: i64,
    pub shelf_id: i64,
    pub title: String,
    #[belongs_to]
    pub shelf: BelongsTo<Shelf>,
}

pub struct Shelves;

#[navis::resource(relations(books))]
impl Resource for Shelves {
    type Model = Shelf;

    fn relations(relations: Relations<Shelf>) -> Relations<Shelf> {
        relations.list(Shelf::books)
    }
}

/// The form writes a title alone, so a book created from a shelf's list couldn't be the shelf's.
#[laravel::input(fills = Book)]
#[validate(anyone)]
pub struct StoreBook {
    pub title: String,
}

pub struct Books;

#[navis::resource(input = StoreBook, relations(shelf))]
impl Resource for Books {
    type Model = Book;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the list `books` of `Shelves` creates records whose `shelf_id` ties them to the Shelf, but the input of `Books` has no field `shelf_id`; add one, or say `.without_create()`"
)]
async fn a_list_whose_form_cant_tie_its_records_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

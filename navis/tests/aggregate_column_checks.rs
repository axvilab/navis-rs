//! A table sorted by a sum of related records that don't list a belongs-to back stops the
//! application at start: the sort follows that relation. In a binary of its own: the resources
//! below break every app built here.

mod support;

use laravel::model::{HasMany, model};
use navis::{Resource, Table};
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
    pub pages: i64,
}

pub struct Shelves;

#[navis::resource(relations(books))]
impl Resource for Shelves {
    type Model = Shelf;

    fn table(table: Table<Shelf>) -> Table<Shelf> {
        table
            .column(Shelf::name)
            .column(Shelf::books)
            .sum(Book::pages)
            .sortable()
    }
}

/// Lists no relation back to the shelf.
pub struct Books;

#[navis::resource]
impl Resource for Books {
    type Model = Book;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the table of `Shelves` sorts by a value of `books`, related records that don't list a belongs-to back to `Shelf`"
)]
async fn a_sum_without_a_way_back_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

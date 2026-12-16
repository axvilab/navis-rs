//! A relation in `rows(..)` is written in one place: naming it among the related lists too stops
//! the application at start. In a binary of its own: the resources below break every app built
//! here.
mod support;

use laravel::model::{HasMany, model};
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
}

#[laravel::input(fills = Book)]
pub struct BookOnShelf {
    #[fill(skip)]
    pub id: Option<i64>,
    pub title: String,
}

#[laravel::input(fills = Shelf)]
#[validate(anyone)]
pub struct StoreShelf {
    pub name: String,
    #[fill(skip)]
    pub books: Vec<BookOnShelf>,
}

pub struct Shelves;

#[navis::resource(input = StoreShelf, rows(books))]
impl Resource for Shelves {
    type Model = Shelf;

    fn relations(relations: Relations<Shelf>) -> Relations<Shelf> {
        relations.list(Shelf::books)
    }
}

pub struct Books;

#[navis::resource]
impl Resource for Books {
    type Model = Book;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the related lists of `Shelf` name `books`, whose records its form writes (`rows(books)`); they are written in one place: name it in `relations(..)` instead, and drop its field from the input"
)]
async fn a_list_of_what_the_form_writes_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

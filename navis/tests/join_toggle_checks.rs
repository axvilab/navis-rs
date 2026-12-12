//! A list switches a join row's column only when the attribute names the join row, which is
//! what reads the rows: a list that switches one the attribute doesn't name stops the
//! application at start. In a binary of its own: the resources below break every app built here.

mod support;

use laravel::model::{BelongsToMany, join_row, joined, model};
use navis::{Relations, Resource};
use support::sqlite;

#[model]
pub struct Shelf {
    pub id: i64,
    pub name: String,
    #[belongs_to_many]
    pub books: BelongsToMany<Book, Placing>,
}

#[model]
pub struct Book {
    pub id: i64,
    pub title: String,
}

#[join_row]
pub struct Placing {
    #[default]
    pub pinned: bool,
}

pub struct Shelves;

#[navis::resource(relations(books))]
impl Resource for Shelves {
    type Model = Shelf;

    fn relations(relations: Relations<Shelf>) -> Relations<Shelf> {
        relations
            .list(Shelf::books)
            .join_toggle(Placing::pinned, |pinned| joined!(Placing { pinned }))
    }
}

pub struct Books;

#[navis::resource]
impl Resource for Books {
    type Model = Book;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the related list `books` of `Shelf` switches `pinned` of its join row, which the attribute doesn't name; name it: `relations(books(join = ..))`"
)]
async fn a_toggle_of_a_join_row_the_attribute_doesnt_name_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

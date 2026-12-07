//! A relation through others only reads, so asking it for what writes or follows a way back
//! stops the application at start: `by`, `through` on a belongs-to, and a table sorted by a sum
//! of its records. In a binary of its own: the resources below break every app built here.

mod support;

use laravel::model::{BelongsTo, HasMany, HasManyThrough, model};
use navis::__private::{Probe, ToModel as _};
use navis::{Resource, Table};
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
    pub pages: i64,
    #[belongs_to]
    pub row: BelongsTo<Row>,
}

pub struct Shelves;

#[navis::resource(relations(rows, books(through = Shelf::rows)))]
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
    expected = "Navis: the table of `Shelves` sorts by a value of `books`, which goes through others; sort it by its count or whether there are any"
)]
async fn a_sum_through_others_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

#[test]
#[should_panic(
    expected = "Navis: `Shelf::books` goes through others, so its records have no relation back to `Shelf`; drop `by`"
)]
fn a_way_back_through_others_stops_the_application() {
    let _ = (&&Probe::<Shelf, _>::new(<Shelf>::books))
        .declare("books")
        .through(Shelf::rows)
        .by(Book::row)
        .spec();
}

#[test]
#[should_panic(
    expected = "Navis: `Row::shelf` is a belongs-to; `through` is for a has-one-through or has-many-through"
)]
fn a_belongs_to_through_others_stops_the_application() {
    let _ = (&&Probe::<Row, _>::new(<Row>::shelf))
        .declare("shelf")
        .through(Row::books)
        .spec();
}

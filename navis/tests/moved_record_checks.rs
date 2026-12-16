//! A list that asks to attach or detach records it couldn't save stops the application at start,
//! saying why. In a binary of its own: the resources below break the apps built here, each test
//! choosing how.

mod support;

use std::cell::Cell;

use laravel::model::{BelongsTo, HasMany, HasManyThrough, model};
use laravel::validation::Sometimes;
use navis::{Form, Relations, Resource};
use support::sqlite;

thread_local! {
    /// What the test asks for; the panel is built on the test's own thread.
    static ASKED: Cell<&'static str> = const { Cell::new("") };
}

#[model]
pub struct Shelf {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub books: HasMany<Book>,
    #[has_many]
    pub notes: HasMany<Note>,
    #[has_many]
    pub lamps: HasMany<Lamp>,
    #[has_many_through(Shelf::books, Book::pages)]
    pub pages: HasManyThrough<Page>,
}

#[model]
pub struct Book {
    pub id: i64,
    pub shelf_id: i64,
    pub title: String,
    #[belongs_to]
    pub shelf: BelongsTo<Shelf>,
    #[has_many]
    pub pages: HasMany<Page>,
}

#[model]
pub struct Page {
    pub id: i64,
    pub book_id: i64,
}

#[model]
pub struct Note {
    pub id: i64,
    pub shelf_id: i64,
}

#[model]
pub struct Lamp {
    pub id: i64,
    pub shelf_id: i64,
    pub name: String,
    #[belongs_to]
    pub shelf: BelongsTo<Shelf>,
}

pub struct Shelves;

#[navis::resource(relations(books, notes, lamps, pages(through = Shelf::books)))]
impl Resource for Shelves {
    type Model = Shelf;

    fn relations(relations: Relations<Shelf>) -> Relations<Shelf> {
        let layout = navis::RelatedLayout::Stacked;
        match ASKED.get() {
            "detach" => relations.list(Shelf::books).attachable().detachable().layout(layout),
            "disabled" => relations.list(Shelf::books).attachable().layout(layout),
            "no form" => relations
                .list(Shelf::lamps)
                .without_create()
                .attachable()
                .layout(layout),
            "no way back" => relations.list(Shelf::notes).attachable().layout(layout),
            "through" => relations.list(Shelf::pages).detachable().layout(layout),
            // The last word holds.
            "read only" => relations.list(Shelf::books).detachable().read_only().layout(layout),
            _ => relations.list(Shelf::books).attachable().layout(layout),
        }
    }
}

#[laravel::input(fills = Book)]
#[validate(anyone)]
pub struct StoreBook {
    pub title: String,
    pub shelf_id: Sometimes<i64>,
}

pub struct Books;

#[navis::resource(input = StoreBook, relations(shelf))]
impl Resource for Books {
    type Model = Book;

    fn form(form: Form<Book>) -> Form<Book> {
        let form = form.field(Book::shelf);
        if ASKED.get() == "disabled" {
            form.only_on_create()
        } else {
            form
        }
    }
}

pub struct Pages;

#[navis::resource]
impl Resource for Pages {
    type Model = Page;
}

pub struct Notes;

#[navis::resource]
impl Resource for Notes {
    type Model = Note;
}

pub struct Lamps;

#[navis::resource(relations(shelf))]
impl Resource for Lamps {
    type Model = Lamp;
}

async fn start(asked: &'static str) {
    ASKED.set(asked);
    let _ = support::app(sqlite()).await;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the list `books` of `Shelves` says `.attachable().detachable()`, but a detached record has no parent, and `StoreBook::shelf_id` can't be empty; make it an `Option`, as the model's column is, or leave out `.detachable()`"
)]
async fn a_column_that_is_never_empty() {
    start("detach").await;
}

#[tokio::test]
#[should_panic(
    expected = "the list `books` of `Shelves` says `.attachable()`, but `shelf_id` of `Books` ties its records to this one, and the edit form doesn't send it (`.only_on_create()`)"
)]
async fn a_field_of_a_new_record() {
    start("disabled").await;
}

#[tokio::test]
#[should_panic(
    expected = "the list `lamps` of `Shelves` says `.attachable()`, but `Lamps` has no form for a record, which its records are saved through"
)]
async fn a_resource_without_a_form() {
    start("no form").await;
}

#[tokio::test]
#[should_panic(
    expected = "the list `notes` of `Shelves` says `.attachable()`, but its records have no belongs-to or morph-to back to `Shelf`, whose column would change"
)]
async fn records_that_do_not_lead_back() {
    start("no way back").await;
}

#[tokio::test]
#[should_panic(
    expected = "the list `pages` of `Shelves` says `.detachable()`, but its relation goes through others, so no column of its records ties them to this one"
)]
async fn a_relation_through_others() {
    start("through").await;
}

#[tokio::test]
async fn what_fits_starts() {
    start("").await;
    start("read only").await;
}

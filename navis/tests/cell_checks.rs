//! A column edited in its cells that no cell could be saved from stops the application at start,
//! saying why. In a binary of its own: the resources below break the apps built here, each test
//! choosing how.

mod support;

use std::cell::Cell;

use laravel::time::Timestamp;
use laravel::validation::Sometimes;
use navis::{Form, Resource, Table};
use support::{Order, Product, sqlite};

thread_local! {
    /// The column the test edits; the panel is built on the test's own thread.
    static EDITED: Cell<&'static str> = const { Cell::new("") };
}

#[laravel::input(fills = Product)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreProduct {
    pub name: String,
    pub price_cents: Sometimes<i64>,
    pub status: Sometimes<String>,
    pub created_at: Option<Timestamp>,
    pub notes: Option<String>,
    /// No column and nothing that starts it.
    #[fill(skip)]
    pub why: String,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        // A setting last, so every arm is a table of one type.
        let rows = navis::PageSize::Rows(25);
        match EDITED.get() {
            "name" => table.column(Product::name).editable().per_page(rows),
            "sku" => table.column(Product::sku).editable().per_page(rows),
            "status" => table.column(Product::status).editable().per_page(rows),
            "price_cents" => table.column(Product::price_cents).editable().per_page(rows),
            "created_at" => table.column(Product::created_at).editable().per_page(rows),
            "notes" => table.column(Product::notes).editable().per_page(rows),
            _ => table.column(Product::id).per_page(rows),
        }
    }

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::status)
            .disabled()
            .field(Product::price_cents)
            .only_on_create()
            .field(Product::notes)
            .textarea()
    }
}

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;

    fn table(table: Table<Order>) -> Table<Order> {
        let table = table.column(Order::reference);
        if EDITED.get() == "reference" {
            table.editable()
        } else {
            table
        }
    }
}

async fn start(edited: &'static str) {
    EDITED.set(edited);
    let _ = support::app(sqlite()).await;
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the table of `Orders` edits `reference` in its cells (`.editable()`), but the resource has no form for a record"
)]
async fn a_resource_without_a_form() {
    start("reference").await;
}

#[tokio::test]
#[should_panic(expected = "edits `sku` in its cells (`.editable()`), but the form's input struct has no such field")]
async fn a_column_the_form_has_not() {
    start("sku").await;
}

#[tokio::test]
#[should_panic(
    expected = "edits `status` in its cells (`.editable()`), but the edit form doesn't send it (`.disabled()`)"
)]
async fn a_field_shown_disabled() {
    start("status").await;
}

#[tokio::test]
#[should_panic(
    expected = "edits `price_cents` in its cells (`.editable()`), but the edit form doesn't send it (`.only_on_create()`)"
)]
async fn a_field_of_a_new_record() {
    start("price_cents").await;
}

#[tokio::test]
#[should_panic(expected = "edits `created_at` in its cells (`.editable()`), but a cell has no control for it")]
async fn a_moment() {
    start("created_at").await;
}

#[tokio::test]
#[should_panic(expected = "edits `notes` in its cells (`.editable()`), but a cell has no control for it")]
async fn a_text_of_several_lines() {
    start("notes").await;
}

#[tokio::test]
#[should_panic(
    expected = "edits `name` in its cells (`.editable()`), but the form also asks for `why`, which no record gives, so no cell could be saved; make `StoreProduct::why` an `Option`/`Sometimes`, or start it from the resource's `edit`"
)]
async fn a_form_that_asks_for_more_than_a_record_has() {
    start("name").await;
}

// Every option follows its item and fits its field: a field of the model or of the input struct
// takes the options of its type, a relation's field picks records of the model it leads to, a
// section takes its own options right after it, settings and blocks go anywhere, and a function
// of its own changes a form in any state.
#![allow(dead_code)]
use laravel::Enum;
use laravel::db::Builder;
use laravel::http::UploadedFile;
use laravel::model::{BelongsTo, BelongsToMany, model};
use laravel::numeric::Decimal;
use navis::block::Callout;
use navis::{AfterSave, Columns, Complete, Currency, Cursor, FileKind, Form, Place};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Placed,
    Paid,
}

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub city: String,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub customer_id: i64,
    pub status: Status,
    pub total_cents: i64,
    pub tax: Option<Decimal>,
    pub price_text: Option<String>,
    pub notes: Option<String>,
    pub photo: Option<String>,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
    #[belongs_to_many(table = "order_tags")]
    pub tags: BelongsToMany<Tag>,
}

#[laravel::input(fills = Order)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreOrder {
    pub number: String,
    pub customer_id: i64,
    pub status: Status,
    pub total_cents: i64,
    pub tax: Option<Decimal>,
    pub price_text: Option<String>,
    pub notes: Option<String>,
    #[fill(skip)]
    pub note_for_packer: Option<String>,
    #[fill(skip)]
    pub photo: Option<UploadedFile>,
    #[fill(skip)]
    pub scans: Vec<UploadedFile>,
}

fn form(form: Form<Order>) -> Form<Order, impl Complete> {
    form.columns(Columns::Two)
        .create_in(Place::Modal)
        .field(Order::number)
        .label("Number")
        .helper("Printed on the box.")
        .placeholder("A-1")
        .disabled_on_edit()
        .field(Order::customer)
        .options(|customers| customers.filter(Customer::city.eq("Kyiv")))
        .record_title(|customer| format!("{} — {}", customer.name, customer.city))
        .creatable(true)
        .editable(true)
        .field(Order::tags)
        .options(|tags: Builder<Tag>| tags)
        .record_title(|tag| tag.name.clone())
        .field(Order::status)
        .searchable()
        .section("Money")
        .columns(Columns::Three)
        .description("Tax included.")
        .block(Callout::new("Prices are in dollars."))
        .field(Order::total_cents)
        .money_minor(Currency::USD)
        .span(Columns::Two)
        .visible_when(Order::status, Status::Paid)
        .field(Order::tax)
        .money(Currency::USD)
        .field(Order::price_text)
        .money(Currency::USD)
        .section("Notes")
        .field(Order::notes)
        .textarea()
        .field(StoreOrder::note_for_packer)
        .markdown()
        .field(StoreOrder::photo)
        .accept(FileKind::Image)
        .disk("public")
        .directory("orders")
        .wide()
        .field(StoreOrder::scans)
        .accept(FileKind::Pdf)
        .field_named("notes")
        .textarea()
        .block(Callout::new("Saved with the order."))
        .after_create(AfterSave::View)
}

/// A section's old description still compiles, deprecated, right after the section.
#[allow(deprecated)]
fn described(form: Form<Order>) -> Form<Order, impl Complete> {
    form.section("Money")
        .section_description("Tax included.")
        .field(Order::total_cents)
}

/// A function of its own takes the form in any state and ends on a finished item.
fn money<C: Cursor>(form: Form<Order, C>) -> Form<Order, impl Complete> {
    form.field(Order::total_cents).money_minor(Currency::USD)
}

fn chained(form: Form<Order>) -> Form<Order, impl Complete> {
    money(form.field(Order::number)).field(Order::notes)
}

fn main() {}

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
use navis::{
    Action, AfterSave, Columns, Complete, Currency, Cursor, Done, FileKind, Form, InputForm, PageContext, Place,
    RecordContext,
};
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
        .kind(navis::kind::MoneyKind::new(Currency::USD))
        .section("Notes")
        .field(Order::notes)
        .textarea()
        .kind(navis::kind::TextareaKind::new(6))
        .field(StoreOrder::note_for_packer)
        .markdown()
        .field(StoreOrder::photo)
        .accept(FileKind::Image)
        .disk("public")
        .directory("orders")
        .wide()
        .field(StoreOrder::scans)
        .accept(FileKind::Pdf)
        .visible_when(StoreOrder::status, Status::Paid)
        .block(Callout::new("Saved with the order."))
        .after_create(AfterSave::View)
}

/// A section's old description and a field named by its text still compile, deprecated.
#[allow(deprecated)]
fn described(form: Form<Order>) -> Form<Order, impl Complete> {
    form.section("Money")
        .section_description("Tax included.")
        .field(Order::total_cents)
        .field_named("notes")
        .textarea()
}

/// A function of its own takes the form in any state and ends on a finished item.
fn money<C: Cursor>(form: Form<Order, C>) -> Form<Order, impl Complete> {
    form.field(Order::total_cents).money_minor(Currency::USD)
}

fn chained(form: Form<Order>) -> Form<Order, impl Complete> {
    money(form.field(Order::number)).field(Order::notes)
}

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
}

/// What an action asks; serde's names are the fields' names.
#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
#[serde(rename_all = "camelCase")]
pub struct Refund {
    pub amount_cents: i64,
    pub reason: Option<String>,
    #[serde(rename = "notify")]
    pub tell_customer: bool,
    pub status: Status,
}

/// An action's form names its input's fields and takes every option about them and its sections.
fn refund() -> impl navis::RowAction<Order> {
    Action::<Order>::new("refund")
        .run(async |_cx: RecordContext<User, Order>, _refund: Refund| Ok(Done::notice("Refunded")))
        .form(|form| {
            form.columns(Columns::One)
                .close_on_click_away(false)
                .field(Refund::amount_cents)
                .label("Amount")
                .money_minor(Currency::USD)
                .field(Refund::status)
                .searchable()
                .section("Why")
                .description("Kept with the order.")
                .columns(Columns::Two)
                .field(Refund::reason)
                .textarea()
                .visible_when(Refund::tell_customer, true)
                .field(Refund::tell_customer)
                .helper("Sends the customer a mail.")
        })
}

/// A function of its own changes an action's form in any state.
fn reasons<C: Cursor>(form: Form<Order, C, Refund>) -> Form<Order, impl Complete, Refund> {
    form.field(Refund::reason).textarea()
}

fn refund_again() -> impl navis::RowAction<Order> {
    Action::<Order>::new("refund")
        .run(async |_refund: Refund| Ok(Done::notice("Refunded")))
        .form(reasons)
}

/// What a page form asks.
#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Message {
    pub subject: String,
    pub body: String,
}

async fn send(_cx: PageContext<User>, _message: Message) -> navis::Result<Done> {
    Ok(Done::notice("Sent"))
}

/// A page's form takes its options in the same order as a resource's.
fn message() -> InputForm<Message, impl Complete> {
    InputForm::new()
        .run(send)
        .columns(Columns::One)
        .field(Message::subject)
        .label("Title")
        .placeholder("What it is about")
        .span(Columns::One)
        .section("Text")
        .description("Plain text.")
        .columns(Columns::Two)
        .field(Message::body)
        .textarea()
        .kind(navis::kind::MarkdownKind)
        .wide()
        .helper("No markdown.")
        .submit_label("Send")
}

/// A page form's fields may come before its handler, and the old description still compiles.
#[allow(deprecated)]
fn message_first() -> InputForm<Message, impl Complete> {
    InputForm::new()
        .section("Text")
        .section_description("Plain text.")
        .field(Message::body)
        .run(send)
}

fn main() {
    let _ = navis::block::Block::from(message());
    let _ = navis::block::Block::from(message_first());
}

impl navis::PanelUser for User {
    fn name(&self) -> String {
        String::new()
    }
    fn email(&self) -> String {
        String::new()
    }
    fn can_access_panel(&self) -> bool {
        true
    }
}

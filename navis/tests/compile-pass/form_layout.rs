// Long forms: tabs, steps, fieldsets and folding sections in every container.
#![allow(dead_code, unused_imports)]
use laravel::db::Builder;
use laravel::http::UploadedFile;
use laravel::model::{BelongsTo, BelongsToMany, model};
use laravel::time::civil::Date;
use navis::block::Callout;
use navis::{Columns, Complete, Currency, FileKind, Form, Icon, InputForm, Place, RecordView};

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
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
    pub total_cents: i64,
    pub shipped_on: Option<Date>,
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
    pub total_cents: i64,
    #[fill(skip)]
    pub photo: Option<UploadedFile>,
}

// Steps hold tabs, tabs hold sections, sections hold fieldsets; each starts with a field, and
// fields before the first of them stand above it. A section folds or sits aside.
fn form(form: Form<Order>) -> Form<Order, impl Complete> {
    form.field(Order::number)
        .step("Order")
        .icon(Icon::FileText)
        .description("What was ordered.")
        .tab("Money")
        .icon(Icon::Tag)
        .section("Total")
        .collapsible()
        .aside()
        .fieldset("Amount")
        .columns(Columns::Two)
        .field(Order::total_cents)
        .step("Customer")
        .fieldset("Who")
        .field(Order::customer_id)
        .section("Files")
        .collapsed()
        .field(StoreOrder::photo)
}

fn view(view: RecordView<Order>) -> RecordView<Order, impl Complete> {
    view.detail(Order::number)
        .tab("Money")
        .section("Total")
        .fieldset("Amount")
        .columns(Columns::Two)
        .detail(Order::total_cents)
        .tab("Customer")
        .detail(Order::customer_id)
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Message {
    pub subject: String,
    pub body: String,
}

fn message() -> InputForm<Message, impl Complete, navis::block::NotRun> {
    InputForm::<Message>::new()
        .step("Subject")
        .field(Message::subject)
        .step("Body")
        .tab("Text")
        .fieldset("Words")
        .field(Message::body)
}

fn main() {}

// Every option of a record's page follows its item: a detail's after any detail, what dresses
// one value after a column's or a belongs-to's detail, a section's right after it, the page's
// columns, label position and empty values before the first detail, settings anywhere, and a
// function of its own changes the page in any state. `.span(..)` takes `Columns` or a `Span`
// on a detail, a form's field, a page's field and a block alike.
#![allow(dead_code)]
use laravel::model::{BelongsTo, BelongsToMany, model};
use navis::block::{Card, NotRun};
use navis::{
    Color, Columns, Complete, Currency, Cursor, Empty, Form, Icon, InputForm, LabelPosition, Place, RecordView, Resource, Span,
    ViewStyle,
};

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
    pub notes: Option<String>,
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
    pub notes: Option<String>,
}

pub struct Orders;

#[navis::resource(input = StoreOrder, relations(customer))]
impl Resource for Orders {
    type Model = Order;

    fn form(form: Form<Order>) -> Form<Order> {
        form.field(Order::number)
            .span(Columns::Two)
            .field(Order::notes)
            .span(Span::Full)
    }

    fn view(view: RecordView<Order>) -> RecordView<Order> {
        view.open_in(Place::Drawer)
            .columns(Columns::Two)
            .label_position(LabelPosition::Inline)
            .empty(Empty::Hide)
            .style(ViewStyle::Details)
            .detail(Order::number)
            .label("Number")
            .span(Columns::Two)
            .label_position(LabelPosition::Above)
            .placeholder("None yet")
            .empty(Empty::Placeholder)
            .hint("On the invoice")
            .helper("Printed on the box.")
            .prefix("No.")
            .suffix("(paper)")
            .color(Color::Success)
            .copyable()
            .link(|order: &Order| format!("/orders/{}", order.number))
            .new_tab()
            .tooltip(|order: &Order| Some(order.number.clone()))
            .icon(Icon::Receipt)
            .detail(Order::customer)
            .copyable()
            .detail(Order::tags)
            .label("Tags")
            .span(Span::Full)
            .empty(Empty::Hide)
            .section("Money")
            .description("Tax included.")
            .columns(Columns::Three)
            .collapsible()
            .collapsed()
            .aside()
            .detail(Order::total_cents)
            .wide()
    }
}

pub struct Customers;

#[navis::resource]
impl Resource for Customers {
    type Model = Customer;
}

/// The old names still compile, deprecated.
#[allow(deprecated)]
fn old_names(view: RecordView<Order>) -> RecordView<Order, impl Complete> {
    view.labels(LabelPosition::Inline)
        .detail(Order::number)
        .section("Money")
        .section_description("Tax included.")
        .detail(Order::total_cents)
}

/// A function of its own takes the page in any state and ends on a finished item.
fn money<C: Cursor>(view: RecordView<Order, C>) -> RecordView<Order, impl Complete> {
    view.detail(Order::total_cents).label("Total")
}

/// A detail takes the kinds a table's column takes, by its value's type.
fn kinds(view: RecordView<Order>) -> RecordView<Order, impl Complete> {
    view.detail(Order::total_cents)
        .money_minor(Currency::USD)
        .detail(Order::id)
        .numeric(0)
        .detail(Order::number)
        .badge()
        .detail(Order::notes)
        .kind(navis::kind::BadgeKind)
}

fn chained(view: RecordView<Order>) -> RecordView<Order, impl Complete> {
    money(view.detail(Order::number)).detail(Order::notes)
}

#[derive(serde::Deserialize, navis::Fields)]
pub struct Message {
    pub subject: String,
    pub body: String,
}

/// Its fields, which the caller gives a handler: `.run(..)` before a page takes it.
fn page_form() -> InputForm<Message, impl Complete, NotRun> {
    InputForm::<Message>::new()
        .field(Message::subject)
        .span(Columns::Two)
        .field(Message::body)
        .span(Span::Full)
}

fn card() -> Card {
    Card::new().span(Columns::Two).span(Span::Full)
}

fn main() {}

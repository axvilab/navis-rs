//! Who gets an item follows every column, filter, detail and field, and the options after it still do.
#![allow(dead_code, unused_imports)]
use laravel::model::{BelongsTo, HasMany, model};
use navis::{Action, Complete, Direction, Done, Form, PageContext, RecordContext, RecordView, Table};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    pub is_admin: bool,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
    #[has_many]
    pub orders: HasMany<Order>,
}

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub user_id: i64,
    pub margin_cents: i64,
    pub photo: Option<String>,
    pub tint: String,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Refund {
    pub amount: i64,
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

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}

fn table(table: Table<Order>) -> Table<Order, impl Complete> {
    table
        .column(Order::number)
        .allowed(admins)
        .label("Number")
        .column(Order::user)
        .allowed(admins)
        .show(User::id)
        .computed("half", |order: &Order| order.margin_cents / 2)
        .allowed(|_: &PageContext<User>| true)
        .group("Money", |group| group.column(Order::margin_cents).allowed(admins))
        .column(Order::photo)
        .image()
        .allowed(admins)
        .round()
        .allowed(admins)
        .disk("private")
        .column(Order::tint)
        .swatch()
        .allowed(admins)
        .filter(Order::margin_cents)
        .allowed(admins)
        .filter(Order::user)
        .allowed(admins)
}

fn users(table: Table<User>) -> Table<User, impl Complete> {
    table
        .column(User::orders)
        .allowed(admins)
        .count()
        .allowed(admins)
        .sortable()
        .filter(User::orders)
        .at_least()
        .allowed(admins)
}

fn form(form: Form<Order>) -> Form<Order, impl Complete> {
    form.field(Order::number)
        .allowed(admins)
        .wide()
        .field(Order::user)
        .allowed(admins)
        .creatable(true)
}

fn view(view: RecordView<Order>) -> RecordView<Order, impl Complete> {
    view.detail(Order::number)
        .allowed(admins)
        .copyable()
        .detail(Order::user)
        .allowed(admins)
        .detail(Order::photo)
        .image()
        .round()
        .allowed(admins)
        .disk("private")
        .detail(Order::tint)
        .swatch()
        .allowed(admins)
}

fn main() {}

// A column is there for a page or not, so its `allowed` has no record.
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
    table.column(Order::margin_cents)
        .allowed(|cx: &RecordContext<User, Order>| cx.record().margin_cents > 0)
}

fn main() {}

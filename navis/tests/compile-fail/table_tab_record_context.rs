// A list is about no record, so a tab has none to take its condition from.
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
    table.column(Order::number)
        .tab_using("Mine", async |cx: RecordContext<User, Order>| Ok(Order::user_id.eq(cx.record().user_id)))
}

fn main() {}

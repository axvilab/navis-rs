// Every option follows its item and fits its column: nullable columns, aggregates and the
// related column `.show(..)` names take the options of the value they show, a filter's options
// follow a filter that takes them, and a function of its own changes a table in any state.
#![allow(dead_code)]
use std::time::Duration;

use laravel::Enum;
use laravel::model::{BelongsTo, BelongsToMany, HasMany, model};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use navis::block::CodeLanguage;
use navis::{Color, Complete, Currency, Cursor, Direction, Icon, PageSize, Table};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Placed,
    Paid,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Local,
    Abroad,
}

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub balance_cents: i64,
    pub notes: Option<String>,
    #[has_many]
    pub orders: HasMany<Order>,
    #[has_many]
    pub reviews: HasMany<Review>,
    #[belongs_to_many(table = "wishlists")]
    pub wishlist: BelongsToMany<Product>,
}

#[model]
pub struct Review {
    pub id: i64,
    pub customer_id: i64,
    pub body: String,
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub price: f64,
}

#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub customer_id: i64,
    pub status: Status,
    pub origin: Option<Origin>,
    pub total_cents: i64,
    pub shipped_on: Option<Date>,
    pub placed_at: Timestamp,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
}

fn totals<C: Cursor>(table: Table<Order, C>) -> Table<Order, impl Complete> {
    table.column(Order::total_cents).label("Total").money_minor(Currency::USD).sortable()
}

/// A built-in kind by its own name, as `.money_minor(..)` names it; a computed column and a
/// count take kinds too.
fn kinds<C: Cursor>(table: Table<Order, C>) -> Table<Order, impl Complete> {
    table
        .column(Order::total_cents)
        .badge()
        .color_by(|order: &Order| if order.total_cents < 0 { Color::Danger } else { Color::Success })
        .column(Order::total_cents)
        .kind(navis::kind::MinorMoneyKind::new(Currency::USD))
        .computed("twice", |order: &Order| order.total_cents * 2)
        .kind(navis::kind::NumberKind::new(0))
}

fn orders(table: Table<Order>) -> Table<Order, impl Complete> {
    let table = table
        .column(Order::number)
        .searchable()
        .sortable()
        .code(CodeLanguage::Text)
        .limit(12)
        .helper(|order: &Order| (order.status == Status::Paid).then(|| "Paid".to_owned()))
        .tooltip(|order: &Order| order.number.clone())
        .link(|order: &Order| format!("/orders/{}", order.id))
        .column(Order::customer)
        .searchable()
        .limit(20)
        .show(Customer::balance_cents)
        .money_minor(Currency::USD)
        .sortable()
        .column(Order::status)
        .badge()
        .color_for(Status::Paid, Color::Success)
        .icon_for(Status::Placed, Icon::Clock)
        .color_by(|order: &Order| (order.total_cents > 100_000).then_some(Color::Warning))
        .column(Order::origin)
        .color_for(Origin::Abroad, Color::Info)
        .column(Order::shipped_on)
        .date()
        .since()
        .column(Order::placed_at)
        .date_time()
        .with_seconds()
        .computed("doubled", |order: &Order| order.total_cents * 2)
        .money_minor(Currency::USD)
        .group("Money", |group| group.column(Order::total_cents).numeric(0))
        .filter(Order::status)
        .default_sort(Order::placed_at, Direction::Descending)
        .row_link(|order: &Order| (order.status == Status::Paid).then(|| format!("/print/{}", order.id)))
        .page_sizes([PageSize::Rows(10), PageSize::All])
        .export_csv();
    totals(table)
}

fn customers(table: Table<Customer>) -> Table<Customer, impl Complete> {
    table
        .column(Customer::name)
        .image()
        .round()
        .disk("s3")
        .label("Photo")
        .searchable()
        .sortable()
        .column(Customer::notes)
        .swatch()
        .wrap()
        .when_some(Some(Color::Warning), |column, color| column.color_for("vip", color))
        .column(Customer::orders)
        .at_most(2)
        .without_expanding()
        .column(Customer::orders)
        .count()
        .sortable()
        .column(Customer::orders)
        .sum(Order::total_cents)
        .money_minor(Currency::USD)
        .column(Customer::orders)
        .max(Order::placed_at)
        .since()
        .column(Customer::orders)
        .avg(Order::total_cents)
        .numeric(2)
        .column(Customer::wishlist)
        .count()
        .column(Customer::wishlist)
        .min(Product::price)
        .money(Currency::EUR)
        .filter(Customer::name)
        .debounce(Duration::ZERO)
        .filter(Customer::notes)
        .debounce(Duration::from_millis(300))
        .filter(Customer::orders)
        .at_least()
        .debounce(Duration::from_millis(300))
        .filter(Customer::wishlist)
        .presence()
        .filter(Customer::reviews)
        .records()
        .per_page(PageSize::Rows(10))
}

fn main() {}

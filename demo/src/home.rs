//! The first page of the panel: how the shop does over the months chosen, what sold best, the
//! latest orders, and the way to everything else.

use std::time::Duration;

use laravel::Enum;
use laravel::prelude::Query;
use laravel::time::tz::TimeZone;
use navis::block::{Block, Button, Chart, Grid, Live, RecordList, Row, Section, Shortcuts, Stat, Text};
use navis::{
    Color, Columns, Currency, Direction, Height, Icon, InputForm, Justify, Look, Page, PageContext, PageSize, Space,
    url,
};
use serde::{Deserialize, Serialize};

use crate::admin;
use crate::models::{Order, OrderLine, OrderStatus, User};
use crate::reports::{by_month, is_paid, money};

/// How many of the shop's last months the page is about.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Quarter,
    HalfYear,
    Year,
}

/// The page's filter, in its address: `?period=year`.
#[laravel::query]
#[derive(Serialize, navis::Fields)]
pub struct Chosen {
    #[default = Period::HalfYear]
    pub period: Period,
}

/// The figures are worked out in blocks of their own, so the page itself asks the database for
/// nothing but the shortcuts' counts.
#[navis::page(dashboard)]
pub async fn home(cx: PageContext<User>, Query(chosen): Query<Chosen>) -> navis::Result<Page> {
    let name = cx.user().name.split_whitespace().next().unwrap_or_default();
    Ok(Page::new(format!("{}, {name}", cx.text("Welcome")))
        .description("How the shop is doing")
        .add(InputForm::new().filters(&chosen).field(Chosen::period).buttons())
        .add(Live::new(figures).refresh(Duration::from_secs(30)))
        .add(
            Grid::new(Columns::Three)
                .gap(Space::Large)
                .add(Live::new(sales).span(Columns::Two))
                .add(Live::new(by_status)),
        )
        .add(
            Grid::new(Columns::Three)
                .gap(Space::Large)
                .add(
                    Live::new(latest)
                        .lazy()
                        .refresh(Duration::from_secs(30))
                        .placeholder_height(Height::Medium)
                        .span(Columns::Two),
                )
                .add(Live::new(best_sellers).lazy().placeholder_height(Height::Medium)),
        )
        .add(Shortcuts::new()))
}

/// The orders of the months chosen, and those months, oldest first.
struct Sales {
    orders: Vec<Order>,
    months: Vec<(i16, i8)>,
}

impl Sales {
    async fn of(period: Period) -> navis::Result<Self> {
        let mut orders = Order::query().get().await?;
        let mut months: Vec<_> = orders.iter().map(month).collect();
        months.sort_unstable();
        months.dedup();
        let shown = match period {
            Period::Quarter => 3,
            Period::HalfYear => 6,
            Period::Year => 12,
        };
        months.drain(..months.len().saturating_sub(shown));
        orders.retain(|order| months.contains(&month(order)));
        Ok(Self { orders, months })
    }

    /// The figure of each month.
    fn monthly(&self, figure: impl Fn(&Order) -> f64) -> Vec<f64> {
        self.months
            .iter()
            .map(|at| {
                self.orders
                    .iter()
                    .filter(|order| month(order) == *at)
                    .map(&figure)
                    .sum()
            })
            .collect()
    }
}

fn month(order: &Order) -> (i16, i8) {
    let at = TimeZone::UTC.to_datetime(order.placed_at);
    (at.year(), at.month())
}

async fn figures(cx: PageContext<User>, Query(chosen): Query<Chosen>) -> navis::Result<Grid> {
    let sales = Sales::of(chosen.period).await?;
    let paid = |order: &Order| if is_paid(order) { money(order) } else { 0.0 };
    let count = |status: OrderStatus| sales.orders.iter().filter(|order| order.status == status).count();
    let revenue: f64 = sales.orders.iter().map(paid).sum();
    let waiting = Order::query()
        .filter(Order::status.eq(OrderStatus::Paid))
        .count()
        .await?;
    Ok(Grid::new(Columns::Four)
        .gap(Space::Large)
        .add(by_month(
            &cx,
            Stat::new("Paid", cx.money(revenue, Currency::USD)).icon(Icon::Wallet),
            &sales.monthly(paid),
            true,
        ))
        .add(by_month(
            &cx,
            Stat::new("Orders", sales.orders.len()).icon(Icon::ShoppingCart),
            &sales.monthly(|_| 1.0),
            true,
        ))
        .add(by_month(
            &cx,
            Stat::new("Cancelled", count(OrderStatus::Cancelled)).icon(Icon::CircleX),
            &sales.monthly(|order| {
                if order.status == OrderStatus::Cancelled {
                    1.0
                } else {
                    0.0
                }
            }),
            false,
        ))
        .add(
            Stat::new("To pack", waiting)
                .icon(Icon::PackageOpen)
                .description("paid, not shipped")
                .link(url::list::<admin::Orders>()),
        ))
}

async fn sales(Query(chosen): Query<Chosen>) -> navis::Result<Block> {
    let sales = Sales::of(chosen.period).await?;
    let paid = sales.monthly(|order| if is_paid(order) { money(order) } else { 0.0 });
    let rows = sales.months.into_iter().zip(paid);
    Ok(Chart::bar("Sales by month", rows, |((year, month), _)| {
        format!("{year}-{month:02}")
    })
    .series("Paid", |(_, paid)| *paid)
    .money(Currency::USD)
    .into())
}

async fn by_status(cx: PageContext<User>, Query(chosen): Query<Chosen>) -> navis::Result<Block> {
    let sales = Sales::of(chosen.period).await?;
    let rows = [
        (OrderStatus::Placed, "Placed"),
        (OrderStatus::Paid, "Paid"),
        (OrderStatus::Shipped, "Shipped"),
        (OrderStatus::Delivered, "Delivered"),
        (OrderStatus::Cancelled, "Cancelled"),
    ]
    .map(|(status, name)| {
        let orders = sales.orders.iter().filter(|order| order.status == status).count();
        (cx.text(name), orders)
    });
    Ok(Chart::donut("Orders by status", rows, |(name, _)| name.clone())
        .series("Orders", |(_, orders)| *orders)
        .into())
}

/// The products most bought on the orders of the months chosen, the cancelled ones left out.
async fn best_sellers(cx: PageContext<User>, Query(chosen): Query<Chosen>) -> navis::Result<Section> {
    let sales = Sales::of(chosen.period).await?;
    let orders: Vec<i64> = sales
        .orders
        .iter()
        .filter(|order| order.status != OrderStatus::Cancelled)
        .map(|order| order.id)
        .collect();
    let lines = OrderLine::query()
        .filter(OrderLine::order_id.is_in(orders))
        .with(OrderLine::product)
        .get()
        .await?;
    let mut sold: Vec<(String, i32)> = Vec::new();
    for line in &lines {
        match sold.iter_mut().find(|(name, _)| *name == line.product.name) {
            Some((_, quantity)) => *quantity += line.quantity,
            None => sold.push((line.product.name.clone(), line.quantity)),
        }
    }
    sold.sort_by(|one, other| other.1.cmp(&one.1).then_with(|| one.0.cmp(&other.0)));
    let mut section = Section::new("Best sellers").icon(Icon::Trophy);
    for (name, quantity) in sold.into_iter().take(5) {
        let quantity = format!("{} {}", cx.number(f64::from(quantity), 0), cx.text("pcs"));
        section = section.add(line_of(name, quantity));
    }
    Ok(section)
}

/// The last orders, whatever the months chosen, as the orders' own table shows them.
async fn latest() -> navis::Result<Section> {
    Ok(Section::new("Latest orders")
        .icon(Icon::Receipt)
        .actions([Button::link("All orders", url::list::<admin::Orders>())
            .look(Look::Outline)
            .color(Color::Neutral)])
        .add(
            RecordList::<admin::Orders>::new()
                .columns((Order::number, Order::customer, Order::status, Order::total_cents))
                .default_sort(Order::placed_at, Direction::Descending)
                .per_page(PageSize::Rows(5))
                .without_footers(),
        ))
}

/// A line of a list: what it is, and its figure at the end.
fn line_of(what: String, figure: String) -> Row {
    Row::new()
        .justify(Justify::Between)
        .add(Text::new(what))
        .add(Text::new(figure).color(Color::Neutral))
}

//! The shop's own page: how it is doing, built of Navis's blocks.

use std::time::Duration;

use laravel::time::tz::TimeZone;
use navis::block::{Badge, Button, Callout, Chart, Grid, Live, Progress, Row, Section, Stat, Text, Trend};
use navis::{Color, Columns, Currency, Icon, Justify, Look, Page, PageContext, Space, url};

use crate::admin;
use crate::models::{Order, OrderStatus, Product, User};

/// Figures of the shop, for the admins: each a total, with a line of its last months and how the
/// last month went against the one before. How many orders wait to be packed keeps up by itself;
/// the low stock comes when scrolled to.
#[navis::page(icon = Icon::ChartColumn, group = admin::SALES, allowed = admins)]
pub async fn reports(cx: PageContext<User>) -> navis::Result<Page> {
    let orders = Order::query().get().await?;
    let month = |order: &Order| {
        let at = TimeZone::UTC.to_datetime(order.placed_at);
        (at.year(), at.month())
    };
    let mut months: Vec<(i16, i8)> = orders.iter().map(month).collect();
    months.sort_unstable();
    months.dedup();
    let months = &months[months.len().saturating_sub(6)..];
    // The figure of each of those months, oldest first.
    let monthly = |figure: &dyn Fn(&Order) -> f64| -> Vec<f64> {
        months
            .iter()
            .map(|at| orders.iter().filter(|order| month(order) == *at).map(figure).sum())
            .collect()
    };
    let is_cancelled = |order: &Order| order.status == OrderStatus::Cancelled;
    let paid: f64 = orders.iter().filter(|order| is_paid(order)).map(money).sum();
    // What each of those months brought in and what it lost.
    let sales = months.iter().map(|at| {
        let total = |wanted: &dyn Fn(&Order) -> bool| -> f64 {
            orders
                .iter()
                .filter(|order| month(order) == *at && wanted(order))
                .map(money)
                .sum()
        };
        (format!("{}-{:02}", at.0, at.1), total(&is_paid), total(&is_cancelled))
    });
    let cancelled = orders.iter().filter(|order| is_cancelled(order)).count();

    Ok(Page::new("Reports")
        .description("How the shop is doing")
        .actions([Button::link("All orders", url::list::<admin::Orders>())
            .look(Look::Outline)
            .color(Color::Neutral)])
        .add(
            Grid::new(Columns::Four)
                .gap(Space::Large)
                .add(Live::new(to_pack).refresh(Duration::from_secs(15)))
                .add(by_month(
                    &cx,
                    Stat::new("Orders", orders.len()).icon(Icon::ShoppingCart),
                    &monthly(&|_| 1.0),
                    true,
                ))
                .add(by_month(
                    &cx,
                    Stat::new("Paid", cx.money(paid, Currency::USD)).icon(Icon::Wallet),
                    &monthly(&|order| if is_paid(order) { money(order) } else { 0.0 }),
                    true,
                ))
                .add(by_month(
                    &cx,
                    Stat::new("Cancelled", cancelled).icon(Icon::CircleX),
                    &monthly(&|order| if is_cancelled(order) { 1.0 } else { 0.0 }),
                    false,
                )),
        )
        .add(Live::new(on_their_way).refresh(Duration::from_secs(15)))
        .add(
            Chart::bar("Sales by month", sales, |(month, ..)| month.clone())
                .series("Paid", |(_, paid, _)| *paid)
                .series("Cancelled", |(.., cancelled)| *cancelled)
                .color(Color::Neutral)
                .stacked()
                .money(Currency::USD),
        )
        .add(
            Grid::new(Columns::Two).add(Live::new(low_stock).lazy()).add(
                Callout::new("Restock before the weekend")
                    .description("Orders double on Saturdays.")
                    .color(Color::Warning)
                    .dismissible(),
            ),
        ))
}

/// Whether the order brought money in.
pub(crate) fn is_paid(order: &Order) -> bool {
    matches!(
        order.status,
        OrderStatus::Paid | OrderStatus::Shipped | OrderStatus::Delivered
    )
}

/// What the order comes to, in dollars.
#[allow(clippy::cast_precision_loss, reason = "a demo's order totals")]
pub(crate) fn money(order: &Order) -> f64 {
    order.total_cents as f64 / 100.0
}

/// The orders paid for and not shipped yet.
async fn to_pack() -> navis::Result<Stat> {
    let waiting = Order::query()
        .filter(Order::status.eq(OrderStatus::Paid))
        .count()
        .await?;
    Ok(Stat::new("To pack", waiting)
        .icon(Icon::PackageOpen)
        .description("paid, not shipped")
        .link(url::list::<admin::Orders>()))
}

/// How many of the orders paid for have left the shop.
async fn on_their_way() -> navis::Result<Progress> {
    let shipped = Order::query()
        .filter(Order::status.is_in([OrderStatus::Shipped, OrderStatus::Delivered]))
        .count()
        .await?;
    let waiting = Order::query()
        .filter(Order::status.eq(OrderStatus::Paid))
        .count()
        .await?;
    Ok(Progress::new("Paid orders shipped", shipped, shipped + waiting))
}

/// The products about to run out.
async fn low_stock() -> navis::Result<Section> {
    let mut low: Vec<Product> = Product::query()
        .get()
        .await?
        .into_iter()
        .filter(|product| product.stock < 10)
        .collect();
    low.sort_by_key(|product| product.stock);
    let mut section = Section::new("Low stock")
        .description("Products with fewer than ten left")
        .icon(Icon::PackageOpen)
        .actions([Button::link("All products", url::list::<admin::Products>())
            .look(Look::Outline)
            .color(Color::Neutral)]);
    for product in low.iter().take(5) {
        let left = if product.stock == 0 {
            Color::Danger
        } else {
            Color::Warning
        };
        section = section.add(
            Row::new()
                .justify(Justify::Between)
                .add(Text::new(product.name.clone()))
                .add(Badge::new(product.stock).color(left)),
        );
    }
    Ok(section)
}

/// A figure with the line of its months and how the last one went against the one before, in
/// per cent, green when it went the good way: up, or down when `more_is_good` is false.
pub(crate) fn by_month(cx: &PageContext<User>, stat: Stat, months: &[f64], more_is_good: bool) -> Stat {
    let stat = stat
        .sparkline(months.iter().copied())
        .link(url::list::<admin::Orders>());
    let [.., before, last] = months else {
        return stat;
    };
    let change = if *before > 0.0 {
        (last - before) / before * 100.0
    } else {
        0.0
    };
    let percent = format!("{}%", cx.number(change.abs(), 0));
    let (trend, good) = match change {
        change if change.abs() < 0.5 => (Trend::flat(), None),
        change if change > 0.0 => (Trend::up(percent), Some(more_is_good)),
        _ => (Trend::down(percent), Some(!more_is_good)),
    };
    let color = match good {
        Some(true) => Color::Success,
        Some(false) => Color::Danger,
        None => Color::Neutral,
    };
    stat.trend(trend).description("month on month").color(color)
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}

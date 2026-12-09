//! The shop's own page: how it is doing, built of Navis's blocks.

use navis::block::{Button, Callout, Grid, Section, Stat, Text, Trend};
use navis::{Color, Columns, Currency, Icon, Look, Page, PageContext, Size, Space};

use crate::models::{Order, OrderStatus, Product, User};

/// Figures of the shop, for the admins.
#[navis::page(icon = Icon::ChartColumn, group = "Sales", allowed = admins)]
async fn reports(cx: PageContext<User>) -> navis::Result<Page> {
    let mut orders = Order::query().get().await?;
    orders.sort_by_key(|order| order.placed_at);
    let paid: i64 = orders
        .iter()
        .filter(|order| matches!(order.status, OrderStatus::Paid | OrderStatus::Shipped))
        .map(|order| order.total_cents)
        .sum();
    #[allow(clippy::cast_precision_loss, reason = "a demo's few orders")]
    let recent: Vec<f64> = orders
        .iter()
        .rev()
        .take(8)
        .rev()
        .map(|order| order.total_cents as f64)
        .collect();
    #[allow(clippy::cast_precision_loss, reason = "a demo's few orders")]
    let paid = paid as f64 / 100.0;
    let cancelled = orders
        .iter()
        .filter(|order| order.status == OrderStatus::Cancelled)
        .count();
    let low: Vec<Product> = Product::query()
        .get()
        .await?
        .into_iter()
        .filter(|product| product.stock < 10)
        .collect();

    let mut low_stock = Section::new(cx.text("Low stock"))
        .description(cx.text("Products with fewer than ten left"))
        .icon(Icon::PackageOpen)
        .actions([Button::link(cx.text("All products"), "/admin/products")
            .look(Look::Plain)
            .size(Size::Small)]);
    for product in low.iter().take(5) {
        low_stock = low_stock.add(Text::new(format!("{} — {}", product.name, product.stock)));
    }

    Ok(Page::new(cx.text("Reports"))
        .description(cx.text("How the shop is doing"))
        .actions([Button::link(cx.text("All orders"), "/admin/orders")
            .look(Look::Outline)
            .color(Color::Neutral)])
        .add(
            Grid::new(Columns::Three)
                .gap(Space::Large)
                .add(
                    Stat::new(cx.text("Orders"), orders.len())
                        .icon(Icon::ShoppingCart)
                        .trend(Trend::up("12%"))
                        .description(cx.text("this month"))
                        .color(Color::Success)
                        .sparkline(recent)
                        .link("/admin/orders"),
                )
                .add(Stat::new(cx.text("Paid"), cx.money(paid, Currency::USD)).icon(Icon::Wallet))
                .add(
                    Stat::new(cx.text("Cancelled"), cancelled)
                        .icon(Icon::CircleX)
                        .trend(Trend::down("2"))
                        .color(Color::Danger),
                ),
        )
        .add(
            Grid::new(Columns::Two).add(low_stock).add(
                Callout::new(cx.text("Restock before the weekend"))
                    .description(cx.text("Orders double on Saturdays."))
                    .color(Color::Warning)
                    .dismissible(true),
            ),
        ))
}

fn admins(user: &User) -> bool {
    user.is_admin
}

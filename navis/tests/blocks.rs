mod support;

use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel::view::View;
use navis::block::{Block, Card, Grid, Heading, Row, Section, Text};
use navis::{Color, Columns, Icon, Justify, Length, Screen, Size, Space, Span, Weight, Width};
use support::{app_routed, sqlite};

/// Every layout block and the text blocks, nested, with their settings.
fn tree() -> Block {
    Grid::new(Columns::Three)
        .gap(Space::Large)
        .add(
            Section::new("Shipping")
                .description("How orders travel")
                .icon(Icon::Truck)
                .collapsible(true)
                .padding(Space::Small)
                .span(Span::Columns(2))
                .add(
                    Text::new("Within two days <b>")
                        .weight(Weight::Bold)
                        .color(Color::Success)
                        .copy(true),
                ),
        )
        .add(
            Card::new()
                .link("/admin/orders")
                .compact(true)
                .add(Heading::new("Orders").size(Size::Large)),
        )
        .add(
            Row::new()
                .justify(Justify::Between)
                .gap(Space::exact(Length::px(20)))
                .width(Width::Full)
                .visible_from(Screen::Tablet)
                .hidden_on(Screen::Wide)
                .class("promo")
                .add(Text::new("Left").mono(true))
                .add(Text::new("Right").size(Size::Small)),
        )
        .into()
}

async fn blocks() -> laravel::Result<View> {
    Ok(view("navis::partials.block", serde_json::json!({ "node": tree() })))
}

#[tokio::test]
async fn blocks_draw_themselves_with_their_settings() -> laravel::Result<()> {
    let (app, _, _) = app_routed(
        sqlite(),
        |panel| panel,
        |route| {
            route.get("/blocks", blocks);
        },
    )
    .await?;
    let page = app.get("/blocks").await;
    page.assert_ok()
        .assert_see("class=\"nv-block nv-grid \"")
        .assert_see("--nv-grid-columns: 3; gap: var(--nv-space-7);")
        .assert_see("data-span=\"2\"")
        .assert_see("<details class=\"nv-section\" style=\"padding: var(--nv-space-4);\" open>")
        .assert_see("How orders travel")
        .assert_see("Within two days &lt;b&gt;")
        .assert_see("data-color=\"success\"")
        .assert_see("font-weight: 700;")
        .assert_see("data-copy=\"Within two days &lt;b&gt;\"")
        .assert_see("<a class=\"nv-card is-link is-compact\" href=\"/admin/orders\">")
        .assert_see("data-size=\"lg\">Orders</h2>")
        .assert_see("class=\"nv-block nv-row promo\" data-from=\"md\" data-hide-on=\"wide\"")
        .assert_see("justify-content: space-between; gap: 20px; width: 100%;")
        .assert_see("data-mono");
    // The text a block shows is escaped: it never becomes markup.
    assert!(!page.text().contains("<b>"));
    Ok(())
}

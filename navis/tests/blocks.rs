mod support;

use laravel::prelude::*;
use laravel::testing::prelude::*;
use laravel::view::View;
use navis::block::{
    Badge, Block, Button, Callout, Card, Detail, EmptyState, Grid, Heading, Row, Section, Stat, Step, Steps, Text,
    Trend,
};
use navis::{
    ButtonContent, Color, Columns, Icon, Justify, LabelPosition, Length, Look, Screen, Side, Size, Space, Span, Weight,
    Width,
};
use support::{app_routed, sqlite};

/// Every layout block and the text blocks, nested, with their settings.
fn tree() -> Block {
    Grid::new(Columns::Three)
        .gap(Space::Large)
        .add(
            Section::new("Shipping")
                .description("How orders travel")
                .icon(Icon::Truck)
                .collapsible()
                .padding(Space::Small)
                .span(Columns::Two)
                .add(
                    Text::new("Within two days <b>")
                        .weight(Weight::Bold)
                        .color(Color::Success)
                        .copyable(),
                ),
        )
        .add(
            Card::new()
                .link("/admin/orders")
                .compact()
                .span(Span::Full)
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
                .without_wrap()
                .add(Text::new("Left").mono())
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
        .assert_see("data-span=\"full\"")
        .assert_see("<details class=\"nv-section\" style=\"padding: var(--nv-space-4);\" open>")
        .assert_see("How orders travel")
        .assert_see("Within two days &lt;b&gt;")
        .assert_see("data-color=\"success\"")
        .assert_see("font-weight: 700;")
        .assert_see("data-copy=\"Within two days &lt;b&gt;\"")
        .assert_see("<a class=\"nv-card is-link is-compact\" href=\"/admin/orders\">")
        .assert_see("data-size=\"lg\">Orders</h2>")
        .assert_see("class=\"nv-block nv-row promo\" data-from=\"md\" data-hide-on=\"wide\"")
        .assert_see("justify-content: space-between; gap: 20px; width: 100%; flex-wrap: nowrap;")
        .assert_see("data-mono");
    // The text a block shows is escaped: it never becomes markup.
    assert!(!page.text().contains("<b>"));
    Ok(())
}

/// `.when` applies an option only when its condition holds, `.when_some` only with a value.
#[test]
fn an_option_from_data_applies_only_when_it_holds() {
    let json = |button: Button| serde_json::to_value(Block::from(button)).expect("a block");
    let plain = || Button::new("Ship");
    assert_eq!(json(plain().when(true, Button::disabled)), json(plain().disabled()));
    assert_eq!(json(plain().when(false, Button::disabled)), json(plain()));
    let tip = |button: Button, text: &str| button.tooltip(text);
    assert_eq!(
        json(plain().when_some(Some("Soon"), tip)),
        json(plain().tooltip("Soon"))
    );
    assert_eq!(json(plain().when_some(None, tip)), json(plain()));
}

/// The content blocks, each with its options.
fn content() -> Block {
    Row::new()
        .add(
            Button::link("Export", "/admin/orders/export")
                .look(Look::Outline)
                .color(Color::Neutral)
                .icon(Icon::Download)
                .icon_side(Side::End)
                .new_tab()
                .badge("3"),
        )
        .add(
            Button::new("Delete")
                .color(Color::Danger)
                .icon(Icon::Trash)
                .content(ButtonContent::Icon)
                .confirm("Sure?"),
        )
        .add(Badge::new("Paid").color(Color::Success).dot().size(Size::Small))
        .add(
            Callout::new("Heads up")
                .description("Stock is low")
                .color(Color::Warning)
                .dismissible()
                .actions([Button::link("Restock", "/admin/restock")]),
        )
        .add(EmptyState::new("No orders yet").icon(Icon::Inbox).compact())
        .add(
            Stat::new("Returns", 3)
                .trend(Trend::up("2"))
                .description("this week")
                .color(Color::Danger)
                .sparkline([1.0, 3.0, 2.0])
                .link("/admin/returns")
                .size(Size::Large),
        )
        .into()
}

async fn contents() -> laravel::Result<View> {
    Ok(view("navis::partials.block", serde_json::json!({ "node": content() })))
}

#[tokio::test]
async fn content_blocks_draw_their_options() -> laravel::Result<()> {
    let (app, _, _) = app_routed(
        sqlite(),
        |panel| panel,
        |route| {
            route.get("/contents", contents);
        },
    )
    .await?;
    let page = app.get("/contents").await;
    page.assert_ok()
        .assert_see("href=\"/admin/orders/export\" target=\"_blank\" rel=\"noopener noreferrer\"")
        .assert_see("data-variant=\"outlined\" data-color=\"gray\"")
        .assert_see("data-confirm=\"Sure?\"")
        .assert_see("aria-label=\"Delete\"")
        .assert_see("Paid")
        .assert_see("Heads up")
        .assert_see("Stock is low")
        .assert_see("data-dismissible")
        .assert_see("/admin/restock")
        .assert_see("No orders yet")
        .assert_see("<a class=\"nv-block nv-stat is-link\" href=\"/admin/returns\" data-size=\"lg\"")
        .assert_see("<div class=\"nv-stat-value\">3</div>")
        .assert_see("data-color=\"danger\"")
        .assert_see("d=\"M0.0,22.0 L50.0,2.0 L100.0,12.0\"");
    Ok(())
}

/// Names and values, as a record's page shows them, on a page of one's own.
fn entries() -> Block {
    Grid::new(Columns::Two)
        .add(
            Detail::new("Email", "olena@example.com")
                .hint("Work")
                .copyable()
                .link("mailto:olena@example.com"),
        )
        .add(Detail::new("Status", Badge::new("Paid").color(Color::Success)).helper("Charged to the card"))
        .add(
            Detail::new("Phone", "")
                .placeholder("Not given")
                .label_position(LabelPosition::Inline),
        )
        .add(Detail::new("Secret", "kept").label_position(LabelPosition::Hidden))
        .into()
}

async fn entry_page() -> laravel::Result<View> {
    Ok(view("navis::partials.block", serde_json::json!({ "node": entries() })))
}

#[tokio::test]
async fn a_detail_shows_a_name_and_its_value() -> laravel::Result<()> {
    let (app, _, _) = app_routed(
        sqlite(),
        |panel| panel,
        |route| {
            route.get("/entries", entry_page);
        },
    )
    .await?;
    app.get("/entries")
        .await
        .assert_ok()
        .assert_see("<dt>Email<span class=\"nv-entry-hint\">Work</span></dt>")
        .assert_see("<a class=\"nv-cell-link\" href=\"mailto:olena@example.com\">")
        .assert_see("data-copy=\"olena@example.com\"")
        .assert_see("Paid")
        .assert_see("<p class=\"nv-entry-helper\">Charged to the card</p>")
        .assert_see("data-label=\"inline\"")
        .assert_see("<span class=\"nv-cell-text is-placeholder\">Not given</span>")
        .assert_see("<dt class=\"nv-visually-hidden\">Secret</dt>");
    Ok(())
}

async fn steps_page() -> laravel::Result<View> {
    let steps = Steps::new()
        .step("Placed", "Feb 2")
        .step("Paid", "")
        .step("Shipped", "Odesa")
        .add(
            Step::new("Delivered")
                .note("Feb 9")
                .icon(Icon::House)
                .color(Color::Info)
                .link("/track"),
        )
        .reached(3)
        .moving(Icon::Ship)
        .color(Color::Success);
    Ok(view(
        "navis::partials.block",
        serde_json::json!({ "node": Block::from(steps) }),
    ))
}

#[tokio::test]
async fn steps_mark_the_way_travelled_and_what_is_on_its_way() -> laravel::Result<()> {
    let (app, _, _) = app_routed(
        sqlite(),
        |panel| panel,
        |route| {
            route.get("/steps", steps_page);
        },
    )
    .await?;
    let page = app.get("/steps").await;
    page.assert_ok()
        .assert_see("<ol class=\"nv-steps\" data-color=\"success\">")
        .assert_see_in_order(&[
            "Placed",
            "Feb 2",
            "Paid",
            "Shipped",
            "Odesa",
            "nv-step-mover",
            "Delivered",
        ])
        .assert_see("<li class=\"nv-step\" data-color=\"info\" aria-current=\"step\">")
        .assert_see("<a href=\"/track\">Delivered</a>");
    assert_eq!(
        page.text().matches("nv-step is-reached").count(),
        3,
        "three steps reached"
    );
    assert_eq!(
        page.text().matches("nv-step-mover").count(),
        1,
        "one ship, after the last step reached"
    );
    assert_eq!(
        page.text().matches(" is-travelled").count(),
        2,
        "the way between the steps reached is travelled"
    );
    page.assert_see("<li class=\"nv-step is-reached is-leaving\">");
    Ok(())
}

async fn still_steps_page() -> laravel::Result<View> {
    let steps = Steps::new()
        .step("Placed", "")
        .step("Paid", "")
        .step("Shipped", "")
        .reached(2);
    Ok(view(
        "navis::partials.block",
        serde_json::json!({ "node": Block::from(steps) }),
    ))
}

/// With nothing on its way, the line after the last step reached is empty, not half travelled.
#[tokio::test]
async fn steps_without_a_moving_icon_leave_the_way_ahead_empty() -> laravel::Result<()> {
    let (app, _, _) = app_routed(
        sqlite(),
        |panel| panel,
        |route| {
            route.get("/steps", still_steps_page);
        },
    )
    .await?;
    let page = app.get("/steps").await;
    page.assert_ok()
        .assert_see("<li class=\"nv-step is-reached is-travelled\">")
        .assert_see("<li class=\"nv-step is-reached\">")
        .assert_dont_see("is-leaving")
        .assert_dont_see("nv-step-mover");
    Ok(())
}

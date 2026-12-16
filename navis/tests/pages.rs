mod support;

use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;
use navis::block::{Badge, Button, Grid, Stat, Text};
use navis::{Color, Columns, Currency, Icon, MenuGroup, Page, PageContext, Resource, Width};
use support::{Product, User, app, products, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    async fn badge(cx: PageContext<User>) -> navis::Result<Option<Badge>> {
        let count = Product::query().count().await?;
        Ok((count > 0).then(|| {
            Badge::new(count.to_string())
                .color(Color::Warning)
                .tooltip(cx.text("In stock"))
        }))
    }
}

/// The menu's groups: Support goes first, by its `sort`, though its page comes later.
const SALES: MenuGroup = MenuGroup::new("Sales").icon(Icon::Wallet);
const SUPPORT: MenuGroup = MenuGroup::new("Support").sort(-1);

/// A page only admins open, in a group of the menu, with blocks that read the database and the
/// page's address.
#[navis::page(icon = Icon::ChartBar, group = SALES, sort = 2, allowed = admins)]
async fn sales_report(cx: PageContext<User>) -> navis::Result<Page> {
    let count = Product::query().count().await?;
    Ok(Page::new(cx.text("Sales report"))
        .description("This month")
        .actions([Button::link("Export", "/admin/products/export")])
        .width(Width::Medium)
        .add(
            Grid::new(Columns::Two)
                .add(Stat::new("Products", count))
                .add(Stat::new("Month", cx.query("month").unwrap_or("all")))
                .add(Stat::new("Paid", cx.money(1234.5, Currency::USD))),
        ))
}

/// The help page's badge in the menu.
async fn help_badge(cx: PageContext<User>) -> navis::Result<Option<Badge>> {
    Ok(Some(Badge::new(cx.text("New")).color(Color::Info).dot()))
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}

/// A page in a group of its own, before the others.
#[navis::page(group = SUPPORT)]
async fn guides(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Guides"))
}

/// A page everyone who enters the panel opens, at an address of its own choosing.
#[navis::page(slug = "help", label = "Help", badge = help_badge)]
async fn help_page(cx: PageContext<User>) -> navis::Result<Page> {
    let paid_at: Timestamp = "2026-01-05T14:09:35Z".parse()?;
    // Still the 5th in UTC, already the 6th on Kyiv's clock.
    let delivered_at: Timestamp = "2026-01-05T23:30:00Z".parse()?;
    Ok(Page::new("Help")
        .add(Text::new(format!("Hello, {}", cx.user().name)))
        .add(Stat::new("Shipped", cx.date(date(2026, 1, 5))))
        .add(Stat::new("Paid at", cx.date_time(paid_at)))
        .add(Stat::new("Delivered", cx.date(delivered_at))))
}

#[tokio::test]
async fn a_page_is_built_of_blocks_and_found_in_the_menu() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 3).await?;

    let page = app.get("/admin/sales-report?month=2026-12").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("<h1 class=\"nv-page-title\">Sales report</h1>")
        .assert_see("This month")
        .assert_see("href=\"/admin/products/export\"")
        .assert_see("<div class=\"nv-stat-value\">3</div>")
        .assert_see("<div class=\"nv-stat-value\">2026-12</div>")
        .assert_see("<div class=\"nv-stat-value\">$1,234.50</div>")
        .assert_see("style=\"--nv-content: 72rem\"")
        // The menu: the page in its group, the other page too.
        .assert_see("Sales")
        .assert_see("/admin/sales-report")
        .assert_see("/admin/help");
    let menu = page.text();
    let link = menu.find("nv-nav").and_then(|nav| menu[nav..].find("sales-report"));
    assert!(link.is_some(), "the menu links the page");
    // The groups by their `sort`, the top first; a group's icon beside its heading.
    page.assert_see_in_order(&[
        "href=\"/admin/help\"",
        "<span class=\"nv-nav-group-label\">Support</span>",
        "href=\"/admin/guides\"",
        "<div class=\"nv-nav-group\"><svg class=\"nv-nav-icon\"",
        "<span class=\"nv-nav-group-label\">Sales</span>",
        "href=\"/admin/sales-report\"",
    ]);

    app.get("/admin/help")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Hello, Demo Admin");
    Ok(())
}

#[tokio::test]
async fn a_page_lets_in_only_whom_it_allows() -> laravel::Result<()> {
    let (app, _, customer) = app(sqlite()).await?;
    let clerk = app
        .scope(async || {
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await
        })
        .await?;
    let dashboard = app.get("/admin").acting_as(&clerk).await;
    dashboard
        .assert_ok()
        .assert_dont_see("/admin/sales-report")
        .assert_see("/admin/help");
    app.get("/admin/sales-report")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    app.get("/admin/sales-report").await.assert_redirect_to("/admin/login");
    app.get("/admin/help").acting_as(&customer).await.assert_forbidden();
    Ok(())
}

/// A page writes dates and moments as the user's language does, moments on the panel's clock
/// (Kyiv's, two hours ahead in winter), as a table's date columns show them; a moment written as
/// a date is the day it falls on there.
#[tokio::test]
async fn a_page_writes_dates_in_the_users_language() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;

    let en = app.get("/admin/help").acting_as(&admin).await;
    assert_eq!(
        stats(&en.assert_ok().text()),
        ["Jan 5, 2026", "Jan 5, 2026, 4:09\u{202f}PM", "Jan 6, 2026"]
    );
    let uk = app
        .get("/admin/help")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await;
    assert_eq!(
        stats(&uk.assert_ok().text()),
        [
            "5 січ. 2026\u{202f}р.",
            "5 січ. 2026\u{202f}р., 16:09",
            "6 січ. 2026\u{202f}р."
        ]
    );
    Ok(())
}

/// The values of a page's stats, in order.
fn stats(html: &str) -> Vec<&str> {
    html.split("<div class=\"nv-stat-value\">")
        .skip(1)
        .filter_map(|rest| rest.split("</div>").next())
        .collect()
}

/// A resource and a page put a badge beside themselves in the menu; a piece of a page HTMX asks
/// for draws no menu, so it works none out; the whole page does.
#[tokio::test]
async fn the_menu_shows_badges() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 3).await?;

    app.get("/admin/help")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-color=\"warning\" data-tooltip=\"In stock\"><span class=\"nv-nav-badge-text\">3")
        .assert_see("<span class=\"nv-visually-hidden\"> (In stock)</span>")
        .assert_see("nv-badge nv-nav-badge has-dot\" data-color=\"info\"><span class=\"nv-nav-badge-text\">New");
    app.get("/admin/help")
        .acting_as(&admin)
        .header("hx-request", "true")
        .await
        .assert_ok()
        .assert_dont_see("In stock");
    // The whole page, put into the body after an action, has its menu.
    app.get("/admin/help")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-body")
        .await
        .assert_ok()
        .assert_see("<body class=\"nv-body\" id=\"nv-body\"")
        .assert_see("data-tooltip=\"In stock\"><span class=\"nv-nav-badge-text\">3");
    // So has the one HTMX brings for the back button, which goes into the body too.
    app.get("/admin/help")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-history-restore-request", "true")
        .await
        .assert_ok()
        .assert_see("data-tooltip=\"In stock\"><span class=\"nv-nav-badge-text\">3");
    // An action sent for no record goes back to the table as any other does, not as a page put
    // where the script puts a dialog.
    app.post("/admin/products/bulk/delete")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-overlay")
        .form([("back", "/admin/products"), ("_confirmed", "1")])
        .await
        .assert_ok()
        .assert_header_contains("hx-location", "\"path\":\"/admin/products\"");
    Ok(())
}

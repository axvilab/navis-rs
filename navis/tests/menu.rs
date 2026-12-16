//! The menu: folding groups, the order of entries, entries under others, and the application's
//! own links in it and in the user menu.

mod support;

use std::sync::atomic::{AtomicUsize, Ordering};

use laravel::model::create;
use laravel::testing::prelude::*;
use navis::block::Badge;
use navis::{Icon, MenuGroup, MenuItem, MenuParent, Navigation, Page, PageContext, Panel, Resource, url};
use support::{
    AuditEntry, AuditEntryPolicy, Order, OrderPolicy, Product, QueryLog, User, app, app_with, products, sqlite,
};

const SALES: MenuGroup = MenuGroup::new("Sales").icon(Icon::Wallet).collapsible();
const OFFICE: MenuGroup = MenuGroup::new("Office").sort(1).collapsed();

pub struct Orders;

#[navis::resource(policy = OrderPolicy)]
impl Resource for Orders {
    type Model = Order;
    const GROUP: Option<MenuGroup> = Some(SALES);
    const SORT: i32 = 5;
}

/// Under the orders, with a badge.
pub struct Refunds;

#[navis::resource]
impl Resource for Refunds {
    type Model = Product;
    const UNDER: Option<MenuParent> = Some(MenuParent::resource::<Orders>());

    async fn badge(_cx: PageContext<User>) -> navis::Result<Option<Badge>> {
        let count = Product::query().count().await?;
        Ok((count > 0).then(|| Badge::new(format!("{count} refunds"))))
    }
}

/// Only admins see it.
pub struct Audit;

#[navis::resource(policy = AuditEntryPolicy)]
impl Resource for Audit {
    type Model = AuditEntry;
    const GROUP: Option<MenuGroup> = Some(OFFICE);
}

/// How many times the badge of a resource out of the menu was asked for.
static HIDDEN_BADGES: AtomicUsize = AtomicUsize::new(0);

/// Out of the menu, so its badge never runs.
pub struct Hidden;

#[navis::resource]
impl Resource for Hidden {
    type Model = Product;
    const IN_MENU: bool = false;

    async fn badge(_cx: PageContext<User>) -> navis::Result<Option<Badge>> {
        HIDDEN_BADGES.fetch_add(1, Ordering::SeqCst);
        Ok(None)
    }
}

/// Before the orders, by its `sort`, though a page.
#[navis::page(group = SALES, sort = -1)]
async fn targets(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Targets"))
}

/// Under a page.
#[navis::page(under = targets)]
async fn history(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("History"))
}

/// Under a resource that a clerk doesn't see.
#[navis::page(under = Audit)]
async fn cameras(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Cameras"))
}

/// At the top, under nothing.
#[navis::page]
async fn help(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Help"))
}

/// At the top, under another page at the top.
#[navis::page(under = help)]
async fn contacts(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Contacts"))
}

/// The sidebar's markup.
fn sidebar(html: &str) -> &str {
    let start = html.find("<nav class=\"nv-nav\">").expect("the menu");
    &html[start..start + html[start..].find("</nav>").expect("the menu's end")]
}

/// The labels of the sidebar's headings and entries, in order.
fn labels(html: &str) -> Vec<&str> {
    sidebar(html)
        .split("<span class=\"nv-nav-")
        .skip(1)
        .filter_map(|part| {
            part.strip_prefix("label\">")
                .or_else(|| part.strip_prefix("group-label\">"))
        })
        .map(|rest| rest.split('<').next().unwrap_or_default())
        .collect()
}

/// The opening tag of the fold of the group headed `label`.
fn fold<'a>(html: &'a str, label: &str) -> &'a str {
    let menu = sidebar(html);
    let heading = menu.find(&format!("group-label\">{label}<")).expect("the group");
    let start = menu[..heading].rfind("<details").expect("a fold");
    &menu[start..=start + menu[start..].find('>').expect("the tag's end")]
}

#[tokio::test]
async fn entries_stand_by_their_sort_and_under_their_parent() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;

    // Nothing under an entry shows until it, or one under it, is open.
    let home = app.get("/admin").acting_as(&admin).await.assert_ok().text();
    assert_eq!(
        labels(&home),
        ["Dashboard", "Help", "Sales", "Targets", "Orders", "Office", "Audit"]
    );
    let orders = app.get("/admin/orders").acting_as(&admin).await.assert_ok().text();
    assert_eq!(
        labels(&orders),
        [
            "Dashboard",
            "Help",
            "Sales",
            "Targets",
            "Orders",
            "Refunds",
            "Office",
            "Audit"
        ]
    );
    assert!(sidebar(&orders).contains("<div class=\"nv-nav-children\" role=\"group\" aria-label=\"Orders\">"));
    let history = app.get("/admin/history").acting_as(&admin).await.assert_ok().text();
    assert_eq!(
        labels(&history),
        [
            "Dashboard",
            "Help",
            "Sales",
            "Targets",
            "History",
            "Orders",
            "Office",
            "Audit"
        ]
    );
    assert_eq!(sidebar(&history).matches("aria-current=\"page\"").count(), 1);
    Ok(())
}

#[tokio::test]
async fn an_entry_whose_parent_the_user_misses_stands_in_its_group() -> laravel::Result<()> {
    let (app, _, _) = app(sqlite()).await?;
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
    let home = app.get("/admin").acting_as(&clerk).await.assert_ok().text();
    assert_eq!(
        labels(&home),
        ["Dashboard", "Help", "Sales", "Targets", "Orders", "Office", "Cameras"]
    );
    Ok(())
}

/// A group folds in a `<details>` the script remembers; the open page's group is open, and
/// leaves what was remembered as it is.
#[tokio::test]
async fn groups_fold_and_the_open_pages_group_is_open() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;

    let home = app.get("/admin").acting_as(&admin).await.assert_ok().text();
    assert_eq!(
        fold(&home, "Sales"),
        "<details class=\"nv-nav-section\" data-persist=\"nv-nav:Sales\" open>"
    );
    assert_eq!(
        fold(&home, "Office"),
        "<details class=\"nv-nav-section\" data-persist=\"nv-nav:Office\">"
    );
    for path in ["/admin/audit", "/admin/cameras"] {
        let inside = app.get(path).acting_as(&admin).await.assert_ok().text();
        assert_eq!(
            fold(&inside, "Office"),
            "<details class=\"nv-nav-section\" open>",
            "{path}"
        );
    }
    Ok(())
}

/// What hides entries says that one of them has a badge: the group's heading, and an entry whose
/// own ones don't show.
#[tokio::test]
async fn a_heading_says_there_is_a_badge_inside() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let said = "(has a badge inside)";

    let home = app.get("/admin").acting_as(&admin).await.assert_ok().text();
    assert!(!home.contains(said), "no badge, no dot");

    products(&app, 2).await?;
    let home = app.get("/admin").acting_as(&admin).await.assert_ok().text();
    assert_eq!(sidebar(&home).matches(said).count(), 2, "the group and the orders");
    let orders = app.get("/admin/orders").acting_as(&admin).await.assert_ok().text();
    assert_eq!(
        sidebar(&orders).matches(said).count(),
        1,
        "the group's, for when it is folded"
    );
    assert!(sidebar(&orders).contains(">2 refunds</span>"));
    Ok(())
}

fn linked(panel: Panel<User>) -> Panel<User> {
    panel
        .menu([
            MenuItem::link("Shop", "https://shop.example.com")
                .icon(Icon::Store)
                .new_tab(),
            MenuItem::link("Cash desk", "/desk").group(SALES).sort(-2),
        ])
        .menu([MenuItem::link("Handbook", url::page::<help>())])
        .user_menu([
            MenuItem::link("Guide", url::page::<help>()).icon(Icon::CircleQuestionMark),
            MenuItem::link("Status", "https://status.example.com").new_tab(),
        ])
}

#[tokio::test]
async fn links_of_the_applications_own_stand_among_the_entries() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), linked).await?;
    let page = app.get("/admin").acting_as(&admin).await;
    let html = page.assert_ok().text();
    assert_eq!(
        labels(&html),
        [
            "Dashboard",
            "Help",
            "Shop",
            "Handbook",
            "Sales",
            "Cash desk",
            "Targets",
            "Orders",
            "Office",
            "Audit"
        ]
    );
    page.assert_see(
        "href=\"https://shop.example.com\" data-label=\"Shop\" target=\"_blank\" rel=\"noopener noreferrer\"",
    )
    .assert_see("<span class=\"nv-visually-hidden\"> (opens in a new tab)</span>")
    .assert_see("href=\"/admin/help\" data-label=\"Handbook\"")
    // The user menu: before "Sign out", in the order written.
    .assert_see_in_order(&["data-density-choice", ">Guide<", ">Status<", "Sign out"])
    .assert_see("tabindex=\"-1\" data-color=\"gray\" href=\"/admin/help\"><svg");
    Ok(())
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the menu item `Trap` leads to \"javascript:alert(1)\", which is no web page, email or phone number"
)]
async fn a_link_that_runs_a_script_stops_the_application() {
    let _ = app_with(sqlite(), |panel| {
        panel.menu([MenuItem::link("Trap", "javascript:alert(1)")])
    })
    .await;
}

#[tokio::test]
#[should_panic(
    expected = "`Orders` and the menu item `Desk` name two menu groups with the heading “Sales”: \
                `Icon::Wallet`, sort 0, collapsible and `Icon::Wallet`, sort 0; define the group once"
)]
async fn a_link_in_a_group_of_another_look_stops_the_application() {
    let _ = app_with(sqlite(), |panel| {
        panel.menu([MenuItem::link("Desk", "/desk").group(MenuGroup::new("Sales").icon(Icon::Wallet))])
    })
    .await;
}

/// `allowed` and the badge run once for a page, a badge only for who gets the entry, and
/// nothing for a piece of a page, which draws no menu.
#[tokio::test]
async fn allowed_and_badges_run_once_a_page_for_those_who_get_the_entry() -> laravel::Result<()> {
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    static ASKED_USER_MENU: AtomicUsize = AtomicUsize::new(0);
    static REFUSED_BADGES: AtomicUsize = AtomicUsize::new(0);

    let (app, admin, _) = app_with(sqlite(), |panel| {
        panel
            .menu([
                MenuItem::link("Queue", "/horizon")
                    .allowed(|cx: &PageContext<User>| {
                        ASKED.fetch_add(1, Ordering::SeqCst);
                        cx.user().is_admin
                    })
                    .badge_using(async |cx: PageContext<User>| {
                        let failed = Product::query().count().await?;
                        Ok(Some(Badge::new(format!("{failed} failed")).tooltip(cx.text("Jobs"))))
                    }),
                MenuItem::link("Vault", "/vault")
                    .allowed(|cx: &PageContext<User>| !cx.user().is_admin)
                    .badge_using(async |_cx: PageContext<User>| {
                        REFUSED_BADGES.fetch_add(1, Ordering::SeqCst);
                        Ok(None)
                    }),
            ])
            .user_menu(
                [MenuItem::link("Secrets", "/secrets").allowed(|cx: &PageContext<User>| {
                    ASKED_USER_MENU.fetch_add(1, Ordering::SeqCst);
                    !cx.user().is_admin
                })],
            )
    })
    .await?;
    products(&app, 3).await?;
    let log = QueryLog::listen(&app).await;

    let (page, queries) = log.count(app.get("/admin/help").acting_as(&admin)).await;
    page.assert_ok()
        .assert_see("data-tooltip=\"Jobs\"><span class=\"nv-nav-badge-text\">3 failed")
        .assert_dont_see("Vault")
        .assert_dont_see("Secrets");
    let counts = queries
        .iter()
        .filter(|sql| sql.to_lowercase().contains("count("))
        .count();
    assert_eq!(counts, 2, "the refunds' badge and the queue's: {queries:#?}");
    assert_eq!(ASKED.load(Ordering::SeqCst), 1);
    assert_eq!(ASKED_USER_MENU.load(Ordering::SeqCst), 1);

    app.get("/admin/help")
        .acting_as(&admin)
        .header("hx-request", "true")
        .await
        .assert_ok();
    assert_eq!(ASKED.load(Ordering::SeqCst), 1, "a piece of a page draws no menu");
    assert_eq!(REFUSED_BADGES.load(Ordering::SeqCst), 0);
    assert_eq!(HIDDEN_BADGES.load(Ordering::SeqCst), 0);
    Ok(())
}

/// In the top bar each group is a drop-down, and so is an entry at the top with others under it.
#[tokio::test]
async fn the_top_bar_folds_what_stands_under_an_entry() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| linked(panel).navigation(Navigation::Top)).await?;
    products(&app, 1).await?;
    let page = app.get("/admin/contacts").acting_as(&admin).await;
    let html = page.assert_ok().text();
    let start = html.find("<nav class=\"nv-top-nav\"").expect("the top bar's menu");
    let menu = &html[start..start + html[start..].find("</nav>").expect("its end")];
    let mut at = 0;
    for part in [
        "nv-top-nav-item nv-dd-trigger is-active",
        "<span>Help</span>",
        "href=\"/admin/help\"",
        "class=\"nv-dd-item is-child\"",
        "href=\"/admin/contacts\" aria-current=\"page\"",
        "href=\"https://shop.example.com\" target=\"_blank\" rel=\"noopener noreferrer\"",
        "(opens in a new tab)",
        "<span>Sales</span><span class=\"nv-badge-inside\"",
        "class=\"nv-dd-item is-child\"",
        "href=\"/admin/refunds\"",
    ] {
        let found = menu[at..].find(part);
        assert!(found.is_some(), "{part} after the part before it, in {menu}");
        at += found.unwrap_or_default() + part.len();
    }
    Ok(())
}

//! Where a record's header puts the actions offered on the record: `.shown(..)` says, as it does
//! for a row; without it a lone action is a button and more than one are the "⋯" menu's items.
mod support;

use laravel::testing::prelude::*;
use navis::action::kind::RowReady;
use navis::{Action, Actions, Color, Done, Form, Icon, RecordContext, Resource, Shown};
use support::{Product, User, app, products, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
}

/// An action offered on the record that only says it ran.
fn act(name: &str) -> Action<Product, RowReady> {
    Action::new(name)
        .icon(Icon::Star)
        .on_record()
        .run(async |_: RecordContext<User, Product>| Ok(Done::notice("Done")))
}

/// Ship pinned as a button, Polish free, Archive pinned in the menu, and Delete.
pub struct Pinned;

#[navis::resource(input = StoreProduct)]
impl Resource for Pinned {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("pinned");

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(act("Ship").shown(Shown::Inline))
            .row(act("Polish"))
            .row(act("Archive").shown(Shown::Menu))
    }
}

/// One action pinned as a button, without Delete.
pub struct LoneButton;

#[navis::resource(input = StoreProduct)]
impl Resource for LoneButton {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("lone-button");

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.without_delete().row(act("Ship").shown(Shown::Inline))
    }
}

/// One action pinned in the menu, without Delete.
pub struct LoneMenu;

#[navis::resource(input = StoreProduct)]
impl Resource for LoneMenu {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("lone-menu");

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.without_delete().row(act("Ship").shown(Shown::Menu))
    }
}

/// One action that says nothing, without Delete.
pub struct LoneFree;

#[navis::resource(input = StoreProduct)]
impl Resource for LoneFree {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("lone-free");

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.without_delete().row(act("Ship"))
    }
}

/// Two actions that say nothing, and Delete.
pub struct SeveralFree;

#[navis::resource(input = StoreProduct)]
impl Resource for SeveralFree {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("several-free");

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.row(act("Ship")).row(act("Polish"))
    }
}

/// One dangerous action that asks first, without Delete.
pub struct LoneDanger;

#[navis::resource(input = StoreProduct)]
impl Resource for LoneDanger {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("lone-danger");

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .without_delete()
            .row(act("Purge").color(Color::Danger).confirm("Purge :title?"))
    }
}

/// A dangerous action as a button and a plain one in the menu.
pub struct DangerInline;

#[navis::resource(input = StoreProduct)]
impl Resource for DangerInline {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("danger-inline");

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .without_delete()
            .row(act("Purge").color(Color::Danger).shown(Shown::Inline))
            .row(act("Polish").shown(Shown::Inline))
            .row(act("Ship").shown(Shown::Menu))
    }
}

/// The opening tags of the page that send the action at `url`.
fn tags<'a>(html: &'a str, url: &str) -> Vec<&'a str> {
    let needle = format!("formaction=\"{url}\"");
    html.match_indices(&needle)
        .map(|(at, _)| {
            let start = html[..at].rfind('<').unwrap_or(0);
            let end = at + html[at..].find('>').unwrap_or(0);
            &html[start..end]
        })
        .collect()
}

fn buttons(html: &str, url: &str) -> usize {
    tags(html, url)
        .iter()
        .filter(|tag| tag.contains("class=\"nv-btn"))
        .count()
}

fn items(html: &str, url: &str) -> usize {
    tags(html, url)
        .iter()
        .filter(|tag| tag.contains("class=\"nv-dd-item\""))
        .count()
}

/// Every page that shows the record's header: its own page, its edit page and their dialogs.
const PAGES: [&str; 2] = ["/1", "/1/edit"];

async fn page(app: &Application, admin: &User, slug: &str, at: &str, dialog: bool) -> String {
    let mut request = app.get(format!("/admin/{slug}{at}")).acting_as(admin);
    if dialog {
        request = request.header("HX-Request", "true").header("HX-Target", "nv-overlay");
    }
    let html = request.await.assert_ok().text();
    let opened = html.contains("id=\"nv-record-dialog\"") || html.contains("id=\"nv-form-dialog\"");
    assert_eq!(opened, dialog, "{slug}{at}");
    html
}

/// The start of the ids of the record's forms: a dialog's are its own.
fn ids(dialog: bool) -> &'static str {
    if dialog { "nv-dialog-" } else { "nv-" }
}

#[tokio::test]
async fn shown_places_an_action_in_the_records_header() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    for at in PAGES {
        for dialog in [false, true] {
            // Ship is a button, and its copy in the menu shows on a phone only; Polish, free
            // among several, and Archive are items of the menu, Delete last.
            let html = page(&app, &admin, "pinned", at, dialog).await;
            assert_eq!(buttons(&html, "/admin/pinned/actions/ship"), 1, "{at} {dialog}");
            assert!(html.contains("class=\"nv-btn is-folding\""), "{at} {dialog}");
            let folded = tags(&html, "/admin/pinned/actions/ship");
            assert!(folded.iter().any(|tag| tag.contains("data-folded")), "{at} {dialog}");
            assert_eq!(buttons(&html, "/admin/pinned/actions/polish"), 0, "{at} {dialog}");
            assert_eq!(items(&html, "/admin/pinned/actions/polish"), 1, "{at} {dialog}");
            assert_eq!(buttons(&html, "/admin/pinned/actions/archive"), 0, "{at} {dialog}");
            assert_eq!(items(&html, "/admin/pinned/actions/archive"), 1, "{at} {dialog}");
            let archive = html.find("/admin/pinned/actions/archive").unwrap_or(usize::MAX);
            let delete = html
                .find(&format!("form=\"{}delete-record\" class=\"nv-dd-item\"", ids(dialog)))
                .unwrap_or(0);
            assert!(archive < delete, "{at} {dialog}");
            assert!(!html.contains("data-folded-only"), "{at} {dialog}");

            // A lone action pinned as a button has no menu to fold into.
            let html = page(&app, &admin, "lone-button", at, dialog).await;
            assert_eq!(buttons(&html, "/admin/lone-button/actions/ship"), 1, "{at} {dialog}");
            assert_eq!(items(&html, "/admin/lone-button/actions/ship"), 0, "{at} {dialog}");
            assert!(!html.contains("is-folding"), "{at} {dialog}");

            // A lone action pinned in the menu is the menu's only item.
            let html = page(&app, &admin, "lone-menu", at, dialog).await;
            assert_eq!(buttons(&html, "/admin/lone-menu/actions/ship"), 0, "{at} {dialog}");
            assert_eq!(items(&html, "/admin/lone-menu/actions/ship"), 1, "{at} {dialog}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn without_shown_the_header_keeps_its_rule() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    for at in PAGES {
        for dialog in [false, true] {
            // A lone action is a button, with no menu.
            let html = page(&app, &admin, "lone-free", at, dialog).await;
            assert_eq!(buttons(&html, "/admin/lone-free/actions/ship"), 1, "{at} {dialog}");
            assert_eq!(items(&html, "/admin/lone-free/actions/ship"), 0, "{at} {dialog}");
            assert!(!html.contains("is-folding"), "{at} {dialog}");

            // Several, and Delete, are all items of the menu, Delete last.
            let html = page(&app, &admin, "several-free", at, dialog).await;
            for action in ["ship", "polish"] {
                let url = format!("/admin/several-free/actions/{action}");
                assert_eq!(buttons(&html, &url), 0, "{at} {dialog} {action}");
                assert_eq!(items(&html, &url), 1, "{at} {dialog} {action}");
            }
            let polish = html.find("/admin/several-free/actions/polish").unwrap_or(usize::MAX);
            let delete = html
                .find(&format!("form=\"{}delete-record\" class=\"nv-dd-item\"", ids(dialog)))
                .unwrap_or(0);
            assert!(polish < delete, "{at} {dialog}");
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_lone_button_keeps_its_actions_color() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    for at in PAGES {
        for dialog in [false, true] {
            // The button and its question are in the action's colour, as in a row.
            let html = page(&app, &admin, "lone-danger", at, dialog).await;
            let tags = tags(&html, "/admin/lone-danger/actions/purge");
            assert_eq!(tags.len(), 1, "{at} {dialog}");
            assert!(tags[0].contains("data-color=\"danger\""), "{at} {dialog}: {}", tags[0]);
            assert!(
                tags[0].contains("data-confirm-color=\"danger\""),
                "{at} {dialog}: {}",
                tags[0]
            );
        }
    }
    Ok(())
}

#[tokio::test]
async fn a_dangerous_button_folds_to_the_menus_end() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    // In a row of the list and in the record's header alike.
    for at in ["", "/1", "/1/edit"] {
        let html = page(&app, &admin, "danger-inline", at, false).await;
        let menu: Vec<(&str, bool)> = html
            .match_indices("class=\"nv-dd-item\"")
            .filter_map(|(at, _)| {
                let tag = &html[html[..at].rfind('<')?..at + html[at..].find('>')?];
                let name = ["purge", "polish", "ship"]
                    .into_iter()
                    .find(|name| tag.contains(&format!("/actions/{name}\"")))?;
                Some((name, tag.contains("data-folded")))
            })
            .collect();
        assert_eq!(menu, [("polish", true), ("ship", false), ("purge", true)], "{at}");
    }
    Ok(())
}

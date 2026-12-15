//! Buttons that run a row action from a notice or a page of blocks, and where they come back to.

mod support;

use laravel::testing::prelude::*;
use navis::block::Button;
use navis::{
    Action, ActionName, Actions, Done, Icon, Notice, Page, PageContext, Permission, RecordContext, Resource, url,
};
use support::{Product, User, app, products, sqlite};

const UNARCHIVE: ActionName<Products> = ActionName::new("Un-archive");
const RENAME: ActionName<Products> = ActionName::new("rename");
const DROP: ActionName<Products> = ActionName::new("drop");
const MISSING: ActionName<Products> = ActionName::new("missing");
const MANY: ActionName<Products> = ActionName::new("many");

#[laravel::input]
#[validate(anyone)]
pub struct Rename {
    #[validate(required)]
    pub name: String,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(Action::new("archive").run(async |cx: RecordContext<User, Product>| {
                let mut product = cx.record().clone();
                product.update().status("archived".to_owned()).await?;
                Ok(Done::notice(Notice::new("Archived").icon(Icon::Archive).actions([
                    Button::action(UNARCHIVE, &product).label("Undo"),
                    Button::link("See <all>", url::list::<Products>()),
                ])))
            }))
            .row(
                Action::new(UNARCHIVE)
                    .label("Put back")
                    .allowed(|cx: &RecordContext<User, Product>| cx.record().status == "archived")
                    .run(async |cx: RecordContext<User, Product>| {
                        let mut product = cx.into_record();
                        product.update().status("active".to_owned()).await?;
                        Ok(Done::notice("Put back"))
                    }),
            )
            .row(
                Action::new(RENAME).run(async |cx: RecordContext<User, Product>, input: Rename| {
                    let mut product = cx.into_record();
                    product.update().name(input.name).await?;
                    Ok(Done::notice("Renamed"))
                }),
            )
            .row(
                Action::new(DROP)
                    .confirm("Drop :title?")
                    .permission(Permission::Delete)
                    .run(async |cx: RecordContext<User, Product>| {
                        cx.into_record().delete().await?;
                        Ok(Done::notice("Dropped"))
                    }),
            )
            .bulk(Action::new(MANY).run_many(async |_: Vec<Product>| Ok(Done::notice("Many"))))
    }
}

/// A page whose buttons act on the first product.
#[navis::page(slug = "desk")]
async fn desk(cx: PageContext<User>) -> navis::Result<Page> {
    let Some(product) = Product::query().first().await? else {
        return Ok(Page::new("Desk"));
    };
    let button = match cx.query("button") {
        Some("missing") => Button::action(MISSING, &product),
        Some("many") => Button::action(MANY, &product),
        _ => Button::action(UNARCHIVE, &product),
    };
    Ok(Page::new("Desk").add(button).add(Button::action(RENAME, &product)))
}

const UNDO: &str = "/admin/products/actions/un-archive";

#[tokio::test]
async fn a_notice_keeps_its_buttons_for_the_next_page() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 2).await?;
    let archived = app
        .post("/admin/products/actions/archive")
        .acting_as(&admin)
        .form([("records[]", "2"), ("back", "/admin/products")])
        .await;
    let page = app
        .get("/admin/products")
        .acting_as(&admin)
        .header("accept-language", "en")
        .with_cookies_from(&archived)
        .await;
    let html = page.text();
    // As a callout, for a page without the script.
    let kept = html
        .split("class=\"nv-kept-notices\"")
        .nth(1)
        .expect("the kept notices");
    let kept = kept.split("nv-page-header").next().unwrap_or_default();
    assert!(kept.contains("Archived"), "{kept}");
    for part in [
        "type=\"submit\"",
        "form=\"nv-buttons\"",
        "formaction=\"/admin/products/actions/un-archive\"",
        "name=\"records[]\"",
        "value=\"2\"",
        ">Undo<",
        "See &lt;all&gt;",
        "href=\"/admin/products\"",
        "data-variant=\"outlined\"",
        "data-size=\"sm\"",
    ] {
        assert!(kept.contains(part), "{part} in {kept}");
    }
    // Through a form that carries the token.
    page.assert_see_in_order(&[
        "id=\"nv-buttons\" method=\"post\"",
        "name=\"_token\"",
        "name=\"_button\"",
    ]);
    // And as JSON for the script: it stays until it is closed, and its markup ends no script.
    let json = html.split("id=\"nv-flashed-notifications\">").nth(1).expect("the JSON");
    let json = json.split("</script>").next().unwrap_or_default();
    let notices: serde_json::Value = serde_json::from_str(json).expect("valid JSON");
    assert_eq!(notices[0]["title"], "Archived");
    assert_eq!(notices[0]["duration"], serde_json::Value::Null);
    let actions = notices[0]["actions"].as_str().unwrap_or_default();
    assert!(
        actions.contains("formaction=\"/admin/products/actions/un-archive\""),
        "{actions}"
    );
    Ok(())
}

#[tokio::test]
async fn a_button_on_a_page_comes_back_to_it() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    app.post("/admin/products/actions/archive")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await;
    app.get("/admin/desk")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["formaction=\"/admin/products/actions/un-archive\"", "Put back"])
        .assert_see_in_order(&["formaction=\"/admin/products/actions/rename\"", "Rename"]);
    // Without the script the browser says which page it was.
    app.post(UNDO)
        .acting_as(&admin)
        .header("Referer", "http://localhost/admin/desk?a=1")
        .form([("records[]", "1"), ("_button", "1")])
        .await
        .assert_redirect_to("/admin/desk?a=1");
    app.assert_database_has("products", serde_json::json!({ "id": 1, "status": "active" }))
        .await;
    // What the action asks comes first, and its form leads back to the page too.
    app.post("/admin/products/actions/rename")
        .acting_as(&admin)
        .header("Referer", "http://localhost/admin/desk")
        .form([("records[]", "1"), ("_button", "1")])
        .await
        .assert_ok()
        .assert_see("name=\"back\" value=\"/admin/desk\"")
        .assert_see("name=\"_button\" value=\"1\"");
    app.post("/admin/products/actions/rename")
        .acting_as(&admin)
        .header("Referer", "http://localhost/admin/products/actions/rename")
        .form([
            ("records[]", "1"),
            ("_button", "1"),
            ("_run", "1"),
            ("name", "Hawser"),
            ("back", "/admin/desk"),
        ])
        .await
        .assert_redirect_to("/admin/desk");
    // With it, HTMX says it.
    app.post("/admin/products/actions/archive")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Current-URL", "http://localhost/admin/desk?b=2#top")
        .form([("records[]", "1"), ("_button", "1")])
        .await
        .assert_header_contains("hx-location", "\"path\":\"/admin/desk?b=2\"");
    Ok(())
}

#[tokio::test]
async fn an_action_that_can_no_longer_run_says_so() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    let pressed = async |key: &str| {
        app.post(UNDO)
            .acting_as(&admin)
            .header("Referer", "http://localhost/admin/desk")
            .form([("records[]", key), ("_button", "1")])
            .await
    };
    for (key, says) in [("1", "You may not do this"), ("99", "This record is gone")] {
        // The product isn't archived; there is no such product.
        let answer = pressed(key).await;
        answer.assert_redirect_to("/admin/desk");
        app.get("/admin/desk")
            .acting_as(&admin)
            .with_cookies_from(&answer)
            .await
            .assert_ok()
            .assert_see(says);
    }
    // The script shows the refusal itself; a row's button is refused as before.
    app.post(UNDO)
        .acting_as(&admin)
        .header("HX-Request", "true")
        .form([("records[]", "1"), ("_button", "1")])
        .await
        .assert_forbidden();
    app.post(UNDO)
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_forbidden();
    // Its question is asked again, and a deleted record's own page is no place to come back to.
    let drop = "/admin/products/actions/drop";
    let from = "http://localhost/admin/products/1";
    app.post(drop)
        .acting_as(&admin)
        .header("Referer", from)
        .form([("records[]", "1"), ("_button", "1")])
        .await
        .assert_ok()
        .assert_see("Drop Product 01?");
    app.assert_database_count("products", 1).await;
    for _ in 0..2 {
        app.post(drop)
            .acting_as(&admin)
            .header("Referer", from)
            .form([("records[]", "1"), ("_button", "1"), ("_confirmed", "1")])
            .await
            .assert_redirect_to("/admin/products");
    }
    Ok(())
}

/// Addresses out of the panel, or none at all.
const OUTSIDE: &[&str] = &[
    "",
    "https://evil.example/admin/products",
    "https://evil.example",
    "http://localhost.evil.example/admin/products",
    "http://localhost@evil.example/admin/products",
    "//evil.example",
    "//evil.example/admin",
    "http://localhost//evil.example",
    "/\\evil.example",
    "/\\/evil.example",
    "\\\\evil.example",
    "/admin\\@evil.example",
    "%2F%2Fevil.example",
    "%2Fadmin",
    "javascript:alert(1)",
    "evil.example",
    "?page=2",
    "/\tevil.example",
    "\t//evil.example",
    "/admin/desk\r\nSet-Cookie: a=b",
    "/admin/de\u{0}sk",
    "/admin/\u{202e}desk",
    "/admin/../secret",
    "/admin/%2e%2e/secret",
    "/admin/.%2E/secret",
    "/admin/..",
    "/admin/products/actions/archive",
];

#[tokio::test]
async fn an_action_comes_back_only_inside_the_panel() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    let archive = async |back: &str| {
        app.post("/admin/products/actions/archive")
            .acting_as(&admin)
            .form([("records[]", "1"), ("back", back)])
            .await
    };
    for back in ["/administrator", "/admin-old/products", "/adminx", "/secret", "/"]
        .iter()
        .chain(OUTSIDE)
    {
        archive(back).await.assert_redirect_to("/admin/products");
    }
    for (back, to) in [
        ("/admin", "/admin"),
        ("/admin/desk", "/admin/desk"),
        (
            "/admin/desk?next=%2F%2Fevil.example",
            "/admin/desk?next=%2F%2Fevil.example",
        ),
        ("http://localhost/admin/desk", "/admin/desk"),
        ("/admin/products?page=2", "/admin/products?page=2"),
    ] {
        archive(back).await.assert_redirect_to(to);
    }
    // The page the browser names is held to the same.
    for from in ["http://evil.example//evil.example/x", "http://localhost/elsewhere"] {
        app.post("/admin/products/actions/archive")
            .acting_as(&admin)
            .header("Referer", from)
            .form([("records[]", "1"), ("_button", "1")])
            .await
            .assert_redirect_to("/admin/products");
    }
    Ok(())
}

/// A debug build, as these tests are, stops at the page with such a button.
#[tokio::test]
async fn an_action_the_resource_does_not_list_stops_the_page() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    for button in ["missing", "many"] {
        app.get(format!("/admin/desk?button={button}"))
            .acting_as(&admin)
            .await
            .assert_status(500);
    }
    Ok(())
}

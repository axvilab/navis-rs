mod support;

use laravel::testing::prelude::*;
use navis::{Form, Resource};
use support::{Product, app, products, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name).section("Stock").field(Product::in_stock)
    }
}

/// The tags of a page, each as the text between `<` and `>`.
fn tags(html: &str) -> Vec<&str> {
    html.split('<')
        .skip(1)
        .map(|rest| rest.split('>').next().unwrap_or(""))
        .collect()
}

/// Every script loads a file or holds JSON, and no element carries an `on…=` handler.
fn assert_no_inline_code(page: &str, html: &str) {
    for tag in tags(html) {
        if tag.starts_with("script") {
            assert!(
                tag.contains(" src=") || tag.contains("type=\"application/json\""),
                "{page}: a script with code: <{tag}>"
            );
        }
        for attribute in tag.split_whitespace().skip(1) {
            let name = attribute.split('=').next().unwrap_or("");
            let handler = name.len() > 2 && name.starts_with("on") && name[2..].chars().all(|c| c.is_ascii_lowercase());
            assert!(
                !(handler && attribute.contains('=')),
                "{page}: an inline handler: <{tag}>"
            );
        }
    }
}

/// Nothing of a JavaScript framework is left in a page.
fn assert_no_framework(page: &str, html: &str) {
    for word in [
        "x-data",
        "x-on:",
        "x-show",
        "x-bind:",
        "x-cloak",
        "@click",
        "alpine",
        "sortable-",
    ] {
        assert!(!html.contains(word), "{page}: {word}");
    }
}

#[tokio::test]
async fn pages_hold_no_inline_code_and_no_framework() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 3).await?;

    let login = app.get("/admin/login").await;
    login.assert_ok();
    assert_no_inline_code("/admin/login", &login.text());
    assert_no_framework("/admin/login", &login.text());

    for page in [
        "/admin",
        "/admin/components",
        "/admin/products",
        "/admin/products/create",
        "/admin/products/1/edit",
    ] {
        let response = app.get(page).acting_as(&admin).await;
        response.assert_ok();
        assert_no_inline_code(page, &response.text());
        assert_no_framework(page, &response.text());
    }
    Ok(())
}

/// The script runs in the head, before the first paint, so it sets the theme the user chose
/// before anything shows; the libraries it works with follow, deferred.
#[tokio::test]
async fn the_script_loads_in_the_head_before_the_libraries() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<script src=\"http://localhost/vendor/navis/js/navis.js")
        .assert_see_in_order(&[
            "js/navis.js",
            "vendor/htmx-2.0.11.min.js",
            "vendor/idiomorph-ext-0.8.0.min.js",
            "</head>",
        ])
        .assert_see("data-density-switch");
    app.get("/vendor/navis/vendor/alpine-csp-3.17.5.min.js")
        .await
        .assert_not_found();
    app.get("/vendor/navis/vendor/sortable-1.15.6.min.js")
        .await
        .assert_not_found();
    Ok(())
}

/// A section that folds is a `<details>`: it opens and closes without the script.
#[tokio::test]
async fn folding_sections_are_details() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/components")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<details class=\"nv-section")
        .assert_see("<summary class=\"nv-section-header\"")
        .assert_see("data-notify=");
    Ok(())
}

/// Row and bulk delete ask in the panel's own dialog, which the layout carries.
#[tokio::test]
async fn deleting_asks_in_the_panels_dialog() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 2).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("id=\"nv-confirm\"")
        .assert_see("data-confirm=\"Delete Product 01?\"")
        .assert_see("data-confirm-yes");
    Ok(())
}

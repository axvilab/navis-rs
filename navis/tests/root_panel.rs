//! A panel at the root of its host, such as an admin on a subdomain of its own.
mod support;

use laravel::testing::prelude::*;
use navis::Resource;
use support::{Product, app_with, products, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
}

#[tokio::test]
async fn a_panel_at_the_root_builds_its_addresses_from_there() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.path("/")).await?;
    products(&app, 2).await?;

    // A guest goes to the sign-in page on the same host, and back where they were going.
    let asked = app.get("/products?page=1").await;
    asked.assert_redirect_to("/login");
    app.get("/login").await.assert_ok().assert_see("action=\"/login\"");
    app.post("/login")
        .with_cookies_from(&asked)
        .form([("email", "demo@example.com"), ("password", "demo-password")])
        .await
        .assert_redirect_to("/products?page=1");

    // The menu, the table and the forms say where they are from the root.
    app.get("/")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/products\"")
        .assert_see("action=\"/theme\"")
        .assert_dont_see("href=\"//");
    app.get("/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("formaction=\"/products/actions/delete\"")
        .assert_dont_see("\"//");

    // Forms of the user menu go back to the page they were sent from, and stay on this host.
    app.post("/density")
        .acting_as(&admin)
        .header("Referer", "http://localhost/products?page=1")
        .form([("density", "compact")])
        .await
        .assert_redirect_to("/products?page=1");
    app.post("/density")
        .acting_as(&admin)
        .header("Referer", "http://evil.example//evil.example/x")
        .form([("density", "compact")])
        .await
        .assert_redirect_to("/");
    // Signing out leads to the sign-in page on this host.
    app.post("/logout").acting_as(&admin).await.assert_redirect_to("/login");
    Ok(())
}

#[tokio::test]
async fn a_panel_path_is_written_one_way() -> laravel::Result<()> {
    // Slashes around the path don't matter.
    let (app, admin, _) = app_with(sqlite(), |panel| panel.path("/back-office/")).await?;
    app.get("/back-office")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("action=\"/back-office/theme\"");
    app.get("/back-office/nothing-here")
        .acting_as(&admin)
        .await
        .assert_not_found();
    Ok(())
}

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

/// At the root the panel's routes take only its own addresses: its script and styles, which the
/// framework serves where no route matches, still load.
#[tokio::test]
async fn a_panel_at_the_root_leaves_the_assets_their_addresses() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.path("/")).await?;
    let page = app.get("/products").acting_as(&admin).await;
    page.assert_ok();
    for (namespace, file) in [("navis-script", "navis.js"), ("navis", "css/navis.css")] {
        let address = app
            .scope(async || Ok::<_, laravel::Error>(laravel::url::vendor_asset(namespace, file)))
            .await?;
        page.assert_see(address.as_str());
        app.get(&address).acting_as(&admin).await.assert_ok();
    }
    // An address that is neither the panel's nor a file is still the panel's 404.
    app.get("/vendor/navis-script/nothing.js")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.get("/nothing/here/at-all")
        .acting_as(&admin)
        .await
        .assert_not_found();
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

/// At the root every path of the host is the panel's, and another host still isn't.
#[tokio::test]
async fn an_action_comes_back_only_to_the_panels_host() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.path("/")).await?;
    let outside = [
        "",
        "?page=2",
        "https://evil.example/products",
        "http://localhost.evil.example/products",
        "http://localhost@evil.example/products",
        "//evil.example",
        "http://localhost//evil.example",
        "/\\evil.example",
        "/\\/evil.example",
        "%2F%2Fevil.example",
        "/\tevil.example",
        "/\t/evil.example",
        "/..//evil.example",
        "/%2e%2e//evil.example",
        "javascript:alert(1)",
        "/products\r\nSet-Cookie: a=b",
        "/products/actions/delete",
    ];
    let inside = ["/", "/desk?a=1", "/%2Fevil.example", "/products?page=2"];
    products(&app, i64::try_from(outside.len() + inside.len()).expect("a few")).await?;
    let cases = outside
        .iter()
        .map(|back| (*back, "/products"))
        .chain(inside.iter().map(|back| (*back, *back)));
    for (at, (back, to)) in cases.enumerate() {
        let key = (at + 1).to_string();
        app.post("/products/actions/delete")
            .acting_as(&admin)
            .form([("records[]", key.as_str()), ("_confirmed", "1"), ("back", back)])
            .await
            .assert_redirect_to(to);
    }
    Ok(())
}

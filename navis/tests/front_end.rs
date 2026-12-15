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
        .assert_see("<script src=\"http://localhost/vendor/navis-script/navis.js")
        .assert_see_in_order(&[
            "navis-script/navis.js",
            "vendor/htmx-2.0.11.min.js",
            "vendor/idiomorph-ext-0.8.0.min.js",
            "</head>",
        ]);
    app.get("/vendor/navis/vendor/alpine-csp-3.17.5.min.js")
        .await
        .assert_not_found();
    app.get("/vendor/navis/vendor/sortable-1.15.6.min.js")
        .await
        .assert_not_found();
    // No chart library until the panel draws charts.
    app.get("/vendor/navis/vendor/chart-4.6.2.umd.min.js")
        .await
        .assert_not_found();
    Ok(())
}

/// Every vendor file the crate ships is listed with its license, and nothing listed is missing.
#[test]
fn every_vendor_file_has_its_license() {
    let root = env!("CARGO_MANIFEST_DIR");
    let licenses = std::fs::read_to_string(format!("{root}/THIRD-PARTY-LICENSES")).unwrap();
    let shipped: Vec<String> = std::fs::read_dir(format!("{root}/public/vendor"))
        .unwrap()
        .map(|entry| format!("public/vendor/{}", entry.unwrap().file_name().to_string_lossy()))
        .collect();
    for file in &shipped {
        assert!(
            licenses.contains(&format!("File: {file}")),
            "{file} has no license entry"
        );
    }
    for listed in licenses.lines().filter_map(|line| line.strip_prefix("File: ")) {
        let listed = listed.split(' ').next().unwrap_or(listed);
        assert!(
            shipped.iter().any(|file| file == listed),
            "{listed} is listed but not shipped"
        );
    }
}

/// The script asks only for addresses the panel answers.
#[test]
fn the_script_asks_only_for_routes_that_exist() {
    let script = include_str!(concat!(env!("OUT_DIR"), "/script/navis.js"));
    for gone in ["/session", "/login?next="] {
        assert!(!script.contains(gone), "navis.js still asks for {gone}");
    }
}

/// The script is joined from its files when the crate is built: one left out of the build
/// script's list would be missing without a word.
#[test]
fn every_file_of_the_script_is_joined() {
    let script = include_str!(concat!(env!("OUT_DIR"), "/script/navis.js"));
    for entry in std::fs::read_dir(format!("{}/resources/script", env!("CARGO_MANIFEST_DIR"))).unwrap() {
        let file = entry.unwrap().path();
        assert!(
            script.contains(&std::fs::read_to_string(&file).unwrap()),
            "{} isn't listed in build.rs",
            file.display()
        );
    }
}

/// A section that folds is a `<details>`: it opens and closes without the script; so does a
/// callout that closes.
#[tokio::test]
async fn folding_sections_are_details() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/components")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<details class=\"nv-section")
        .assert_see("<summary class=\"nv-section-header\"")
        .assert_see("<details class=\"nv-callout-dismissible\" data-color=\"info\" open data-dismissible><summary class=\"nv-callout-dismiss\" aria-label=\"Dismiss\" data-dismiss>")
        .assert_see("data-notify=");
    Ok(())
}

/// The user menu is a `<details>` too: the avatar opens it without the script.
#[tokio::test]
async fn the_user_menu_opens_without_the_script() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("<details class=\"nv-dd\" data-dropdown data-placement=\"bottom-end\">")
        .assert_see("<summary class=\"nv-dd-trigger nv-avatar-button\" data-dropdown-trigger aria-label=\"User menu\">")
        .assert_see("data-dropdown-panel role=\"menu\" aria-label=\"User menu\" tabindex=\"-1\">");
    Ok(())
}

/// On a narrow window the menu is a drawer that opens without the script: its toggle is a link
/// to `#nv-sidebar`, which the stylesheet opens by the address, and the scrim behind it a link
/// back to the content, which closes it.
#[tokio::test]
async fn the_drawer_opens_without_the_script() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("<aside class=\"nv-sidebar\" id=\"nv-sidebar\"")
        .assert_see_in_order(&[
            "<header class=\"nv-topbar\">",
            "<a class=\"nv-btn is-square nv-sidebar-toggle\"",
            "href=\"#nv-sidebar\"",
            "data-sidebar-toggle=\"\" aria-controls=\"nv-sidebar\">",
        ])
        .assert_see(
            "<a class=\"nv-scrim\" href=\"#content\" data-sidebar-close aria-label=\"Close the menu\" hidden></a>",
        );
    let css = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/public/css/navis.css"))?;
    assert!(css.contains(":root:not([data-script]) .nv-sidebar:target { transform: none; }"));
    Ok(())
}

/// The sidebar folds to a rail of icons by a button in its own head, beside the brand; the top
/// bar's button is for the narrow window's drawer only.
#[tokio::test]
async fn the_sidebar_folds_by_its_own_button() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin").acting_as(&admin).await;
    page.assert_ok().assert_see_in_order(&[
        "<aside class=\"nv-sidebar\" id=\"nv-sidebar\"",
        "<div class=\"nv-sidebar-head\">",
        "<a class=\"nv-brand\"",
        "<button class=\"nv-btn is-square nv-sidebar-toggle nv-sidebar-head-toggle\"",
        "aria-label=\"Show or hide the menu\"",
        "data-sidebar-toggle=\"\" aria-controls=\"nv-sidebar\">",
        "</aside>",
        "<header class=\"nv-topbar\">",
    ]);
    let css = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/public/css/navis.css"))?;
    assert!(css.contains("[data-sidebar-mode=\"rail\"] .nv-topbar .nv-sidebar-toggle { display: none; }"));
    Ok(())
}

/// The table's search has no button: it searches as the user types, and Enter sends it without
/// the script. A button inside a box, such as the sign-in page's eye, is `nv.affix_button`.
#[tokio::test]
async fn buttons_in_a_box_are_one_kind() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    let page = app.get("/admin/products").acting_as(&admin).await;
    page.assert_ok()
        .assert_see_in_order(&[
            "<form class=\"nv-search-form\" id=\"nv-search-form\"",
            "<input class=\"nv-control-input\" type=\"search\"",
            "</form>",
        ])
        .assert_dont_see("<span class=\"nv-btn-label\">Search</span>");
    let login = app.get("/admin/login").await;
    login.assert_ok().assert_see("<button type=\"button\" class=\"nv-affix-button\" aria-label=\"Show password\" aria-pressed=\"false\" data-password-toggle=\"\" aria-controls=\"nv-password\">");
    Ok(())
}

/// Every drop-down is a `<details>` whose trigger is its `<summary>`: none waits for the script
/// to open, and no panel is `hidden`.
#[tokio::test]
async fn every_menu_opens_without_the_script() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin/components").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("<details class=\"nv-dd\" data-dropdown data-placement=\"bottom-start\">")
        .assert_see("<summary class=\"nv-btn nv-dd-trigger\" data-variant=\"outlined\" data-color=\"gray\" data-dropdown-trigger>");
    let html = page.text();
    for tag in tags(&html) {
        if tag.contains("data-dropdown ") || tag.ends_with("data-dropdown") {
            assert!(tag.starts_with("details "), "a menu that isn't a <details>: <{tag}>");
        }
        if tag.contains("data-dropdown-trigger") {
            assert!(tag.starts_with("summary "), "a trigger that isn't a <summary>: <{tag}>");
        }
        if tag.contains("data-dropdown-panel") {
            assert!(
                !tag.contains(" hidden"),
                "a panel hidden until the script shows it: <{tag}>"
            );
        }
    }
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

/// The nonce a response's policy allows, from its `script-src`.
fn nonce_of(policy: &str) -> String {
    policy
        .split(';')
        .find(|directive| directive.trim().starts_with("script-src "))
        .and_then(|directive| directive.split("'nonce-").nth(1))
        .and_then(|rest| rest.split('\'').next())
        .unwrap_or_default()
        .to_owned()
}

/// A policy's `style-src`, which holds `<style>` elements and stylesheets (not `style=""`).
fn style_src(policy: &str) -> &str {
    policy
        .split(';')
        .map(str::trim)
        .find(|directive| directive.starts_with("style-src "))
        .unwrap_or_default()
}

/// Every `<style>` of a page carries the policy's nonce, and so does any other tag with one.
fn assert_nonces_are(page: &str, html: &str, nonce: &str) {
    for tag in tags(html) {
        if tag == "style" || tag.starts_with("style ") {
            assert!(tag.contains(" nonce="), "{page}: a style without the nonce: <{tag}>");
        }
    }
    for found in html
        .split(" nonce=\"")
        .skip(1)
        .map(|rest| rest.split('"').next().unwrap_or(""))
    {
        assert_eq!(found, nonce, "{page}: a tag's nonce isn't the policy's");
    }
}

/// Every page of the panel, the sign-in and error pages too, is sent with a strict policy whose
/// nonce is new for each request and is the one any `<style>` or `<script>` of the page carries.
#[tokio::test]
async fn pages_are_sent_with_a_strict_policy() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 2).await?;

    let login = app.get("/admin/login").await;
    login.assert_ok();
    let policy = login.header("content-security-policy").unwrap_or_default().to_owned();
    let nonce = nonce_of(&policy);
    assert!(nonce.len() >= 16, "no nonce in: {policy}");
    for directive in [
        "default-src 'self'",
        &format!("script-src 'self' 'nonce-{nonce}'"),
        &format!("style-src 'self' 'nonce-{nonce}'"),
        "style-src-attr 'unsafe-inline'",
        "img-src 'self' data: blob:",
        "object-src 'none'",
        "base-uri 'self'",
        "frame-ancestors 'self'",
        "form-action 'self'",
    ] {
        assert!(
            policy.split("; ").any(|part| part == directive),
            "{directive} not in: {policy}"
        );
    }
    assert!(!policy.contains("unsafe-eval"), "{policy}");
    assert_nonces_are("/admin/login", &login.text(), &nonce);

    let again = app.get("/admin/login").await;
    let other = nonce_of(again.header("content-security-policy").unwrap_or_default());
    assert!(!other.is_empty() && other != nonce, "the nonce stays the same: {other}");

    for page in [
        "/admin",
        "/admin/products",
        "/admin/products/1/edit",
        "/admin/nothing-here",
    ] {
        let response = app.get(page).acting_as(&admin).await;
        let policy = response
            .header("content-security-policy")
            .unwrap_or_default()
            .to_owned();
        let nonce = nonce_of(&policy);
        assert!(!nonce.is_empty(), "{page}: no policy with a nonce: {policy}");
        if page == "/admin/nothing-here" {
            response.assert_not_found();
        } else {
            response.assert_ok();
        }
        assert!(!style_src(&policy).contains("unsafe-inline"), "{page}: {policy}");
        assert_nonces_are(page, &response.text(), &nonce);
    }
    Ok(())
}

/// An error under the panel's path is drawn by the panel, in its look and language, with the
/// nonce, under the same strict policy; one outside it is left to the application.
#[tokio::test]
async fn errors_in_the_panel_are_its_own_pages() -> laravel::Result<()> {
    let (app, admin, customer) = app(sqlite()).await?;
    let checks = [
        (
            app.get("/admin/nothing-here").acting_as(&admin).await,
            404,
            "Page not found",
        ),
        (
            app.get("/admin/a/b/c/d/e").acting_as(&admin).await,
            404,
            "Page not found",
        ),
        (app.get("/admin").acting_as(&customer).await, 403, "No access"),
    ];
    for (response, status, heading) in checks {
        response
            .assert_status(status)
            .assert_see("class=\"nv-error-page\"")
            .assert_see(&format!("<p class=\"nv-error-code\" aria-hidden=\"true\">{status}</p>"))
            .assert_see(heading)
            .assert_see("Back to the dashboard")
            .assert_see("/vendor/navis/css/navis.css");
        let policy = response
            .header("content-security-policy")
            .unwrap_or_default()
            .to_owned();
        let nonce = nonce_of(&policy);
        assert!(!nonce.is_empty(), "{status}: no policy with a nonce: {policy}");
        assert!(
            policy.contains(&format!("style-src 'self' 'nonce-{nonce}';")),
            "{status}: {policy}"
        );
        assert!(!style_src(&policy).contains("unsafe-inline"), "{status}: {policy}");
        assert_nonces_are(heading, &response.text(), &nonce);
    }

    let picked = app
        .post("/admin/language")
        .acting_as(&admin)
        .from("/admin")
        .form([("lang", "uk")])
        .await;
    app.get("/admin/nothing-here")
        .acting_as(&admin)
        .with_cookies_from(&picked)
        .await
        .assert_not_found()
        .assert_see("lang=\"uk\"")
        .assert_see("Сторінку не знайдено");

    app.get("/elsewhere")
        .await
        .assert_not_found()
        .assert_dont_see("nv-error-page");
    Ok(())
}

/// A form sent with a token its session doesn't hold, such as one left open after the session
/// ended, gets the page that says it went stale, signed in or not, with the script or without:
/// the framework answers 403 for it, as for a refusal, and marks it with `X-CSRF-Error`. A real
/// refusal still says so.
#[tokio::test]
async fn a_stale_form_says_so_and_a_refusal_stays_one() -> laravel::Result<()> {
    let (app, admin, customer) = app(sqlite()).await?;
    products(&app, 1).await?;
    for (signed_in, script) in [(true, false), (false, false), (true, true), (false, true)] {
        let case = format!("signed in: {signed_in}, script: {script}");
        let mut request = app
            .post("/admin/products/1")
            .header("sec-fetch-site", "cross-site")
            .form([("_token", "stale"), ("name", "Rope")]);
        if signed_in {
            request = request.acting_as(&admin);
        }
        if script {
            request = request.header("HX-Request", "true");
        }
        let sent = request.await;
        sent.assert_status(403)
            .assert_header("x-csrf-error", "token-mismatch")
            .assert_see("class=\"nv-error-page\"")
            .assert_see("This page has expired")
            .assert_see("Back to the dashboard")
            .assert_dont_see("nv-error-code")
            .assert_dont_see("No access");
        let policy = sent.header("content-security-policy").unwrap_or_default().to_owned();
        let nonce = nonce_of(&policy);
        assert!(!nonce.is_empty(), "{case}: no policy with a nonce: {policy}");
        assert_nonces_are(&case, &sent.text(), &nonce);
    }

    app.get("/admin")
        .acting_as(&customer)
        .await
        .assert_status(403)
        .assert_header_missing("x-csrf-error")
        .assert_see("<p class=\"nv-error-code\" aria-hidden=\"true\">403</p>")
        .assert_see("No access")
        .assert_dont_see("This page has expired");

    // The script tells the stale form's 403 from a refusal by the header.
    let script = app.get("/vendor/navis-script/navis.js").await;
    script.assert_ok();
    assert!(
        script
            .text()
            .contains(r#"getResponseHeader("X-CSRF-Error") === "token-mismatch""#)
    );
    Ok(())
}

/// HTMX doesn't add its indicator styles as an inline `<style>`, which the policy would block;
/// the panel's stylesheet holds them.
#[tokio::test]
async fn htmx_adds_no_inline_style() -> laravel::Result<()> {
    let (app, _, _) = app(sqlite()).await?;
    app.get("/admin/login").await.assert_ok().assert_see_in_order(&[
        r#"<meta name="htmx-config" content='{"includeIndicatorStyles":false}'>"#,
        "vendor/htmx-2.0.11.min.js",
    ]);
    let css = app.get("/vendor/navis/css/navis.css").await;
    css.assert_ok();
    assert!(css.text().contains(".htmx-request .htmx-indicator"));
    Ok(())
}

/// The application adds sources to a kind of content; the rest of the policy stays, the nonce
/// too, and pages outside the panel are left alone.
#[tokio::test]
async fn the_application_adds_to_the_policy() -> laravel::Result<()> {
    use laravel::Application;
    use laravel::model;
    use navis::Panel;
    use navis::csp::{Csp, Source};
    use support::User;

    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_views(support::views)
        .with_config(|config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", sqlite());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(
                Panel::<User>::new().content_security_policy(
                    Csp::new()
                        .img(Source::host("images.example.com"))
                        .style(Source::host("https://fonts.example.com"))
                        .font(Source::host("https://fonts.example.com")),
                ),
            );
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/", async || "Home");
            });
        })
        .create();

    let login = app.get("/admin/login").await;
    let policy = login.header("content-security-policy").unwrap_or_default().to_owned();
    let nonce = nonce_of(&policy);
    assert!(!nonce.is_empty(), "{policy}");
    let parts: Vec<&str> = policy.split("; ").collect();
    for directive in [
        "img-src 'self' data: blob: images.example.com",
        &format!("style-src 'self' https://fonts.example.com 'nonce-{nonce}'"),
        "font-src 'self' https://fonts.example.com",
        "object-src 'none'",
    ] {
        assert!(parts.contains(&directive), "{directive} not in: {policy}");
    }

    app.get("/")
        .await
        .assert_ok()
        .assert_header_missing("content-security-policy");
    Ok(())
}

/// Leaving a page form through its Cancel link doesn't ask about changes not saved: the link is
/// marked, and the script knows the mark. A form in a dialog closes with its Cancel instead.
#[tokio::test]
async fn cancel_leaves_a_form_without_asking() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    products(&app, 1).await?;
    let page = app.get("/admin/products/1/edit").acting_as(&admin).await;
    page.assert_ok().assert_see("data-unsaved-alert=");
    let cancel = tags(&page.text())
        .into_iter()
        .find(|tag| tag.starts_with("a ") && tag.contains("data-unsaved-skip"))
        .map(str::to_owned);
    assert!(
        cancel
            .as_deref()
            .is_some_and(|tag| tag.contains("href=\"/admin/products\"")),
        "{cancel:?}"
    );

    let dialog = app
        .get("/admin/products/1/edit")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-overlay")
        .await;
    dialog
        .assert_ok()
        .assert_dont_see("data-unsaved-skip")
        .assert_see("data-modal-close");

    let script = app.get("/vendor/navis-script/navis.js").await;
    assert!(
        script.text().contains("data-unsaved-skip"),
        "navis.js doesn't know the mark"
    );
    Ok(())
}

mod support;

use laravel::testing::prelude::*;
use support::{app, sqlite};

#[tokio::test]
async fn guests_are_sent_to_sign_in_and_back() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;

    let response = app.get("/admin").await;
    response.assert_redirect_to("/admin/login");

    app.get("/admin/login")
        .await
        .assert_ok()
        .assert_see("Harbor Supplies")
        .assert_see("name=\"email\"")
        .assert_see("name=\"password\"");

    let signed_in = app
        .post("/admin/login")
        .with_cookies_from(&response)
        .form([("email", "Demo@Example.com"), ("password", "demo-password")])
        .await;
    signed_in.assert_redirect_to("/admin").assert_authenticated_as(&admin);
    Ok(())
}

#[tokio::test]
async fn wrong_passwords_and_non_admins_get_the_same_answer() -> laravel::Result<()> {
    let (app, _, _) = app(sqlite()).await?;
    for (email, password) in [
        ("demo@example.com", "wrong"),
        ("customer@example.com", "demo-password"),
        ("nobody@example.com", "demo-password"),
    ] {
        app.post("/admin/login")
            .from("/admin/login")
            .form([("email", email), ("password", password)])
            .await
            .assert_redirect_back_with_errors(&["email"])
            .assert_guest();
    }
    Ok(())
}

#[tokio::test]
async fn a_signed_in_customer_may_not_enter() -> laravel::Result<()> {
    let (app, _, customer) = app(sqlite()).await?;
    app.get("/admin").acting_as(&customer).await.assert_forbidden();
    Ok(())
}

#[tokio::test]
async fn the_dashboard_shows_the_shell() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<title>Dashboard · Harbor Supplies</title>")
        .assert_see("data-density=\"comfortable\"")
        .assert_see("class=\"nv-sidebar\"")
        .assert_see("aria-current=\"page\"")
        .assert_see("Demo Admin")
        .assert_see("demo@example.com")
        .assert_see("data-density-choice=\"compact\"")
        .assert_see("data-theme-choice=\"dark\"")
        .assert_see("/vendor/navis/css/navis.css")
        .assert_see("Sign out")
        .assert_see("Nothing on the dashboard yet");
    Ok(())
}

#[tokio::test]
async fn the_language_is_remembered() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let picked = app
        .post("/admin/language")
        .acting_as(&admin)
        .from("/admin")
        .form([("lang", "uk")])
        .await;
    picked.assert_redirect();
    app.get("/admin")
        .acting_as(&admin)
        .with_cookies_from(&picked)
        .await
        .assert_ok()
        .assert_see("lang=\"uk\"");
    Ok(())
}

#[tokio::test]
async fn every_built_in_language_is_in_the_switch() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin").acting_as(&admin).await;
    page.assert_ok();
    for (code, name) in [
        ("en", "English"),
        ("uk", "Українська"),
        ("de", "Deutsch"),
        ("es", "Español"),
        ("fr", "Français"),
        ("it", "Italiano"),
        ("ja", "日本語"),
        ("nl", "Nederlands"),
        ("pl", "Polski"),
        ("pt_BR", "Português (Brasil)"),
        ("tr", "Türkçe"),
        ("zh_CN", "简体中文"),
    ] {
        page.assert_see(&format!("value=\"{code}\""));
        page.assert_see(&format!("<span class=\"nv-dd-label\">{name}</span>"));
    }
    // The page's language is written the way browsers read it.
    page.assert_see("lang=\"pt-BR\"").assert_see("lang=\"zh-CN\"");
    // One folded row says the current language; only it is checked.
    page.assert_see("<details class=\"nv-menu-languages\">")
        .assert_see("<span class=\"nv-language-current\" lang=\"en\">English");
    assert_eq!(
        page.text()
            .matches("aria-checked=\"true\" class=\"nv-dd-item nv-language\"")
            .count(),
        1
    );
    app.get("/admin")
        .acting_as(&admin)
        .header("accept-language", "pt-BR,pt;q=0.9")
        .await
        .assert_ok()
        .assert_see("<html lang=\"pt-BR\"")
        .assert_see("Ainda não há nada no início");
    Ok(())
}

#[tokio::test]
async fn signing_out_and_assets() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.post("/admin/logout")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/login")
        .assert_guest();
    app.get("/vendor/navis/css/navis.css").await.assert_ok();
    app.get("/vendor/navis/js/navis.js").await.assert_ok();
    Ok(())
}

/// Every component renders: the gallery uses each of them, in debug builds.
#[tokio::test]
async fn the_component_gallery_renders() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin/components")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Buttons")
        .assert_see("nv-avatar")
        .assert_see("nv-otp-box")
        .assert_see("nv-pagination");
    Ok(())
}

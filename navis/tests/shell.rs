mod support;

use laravel::testing::prelude::*;
use navis::Language;
use support::{app, app_with, sqlite};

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

/// Too many tries from one address bring back the sign-in form, saying how long to wait, not an
/// error page that leads a guest to the dashboard.
#[tokio::test]
async fn too_many_tries_say_how_long_to_wait() -> laravel::Result<()> {
    let (app, _, _) = app(sqlite()).await?;
    let attempt = || {
        app.post("/admin/login")
            .from("/admin/login")
            .form([("email", "demo@example.com"), ("password", "wrong")])
    };
    for _ in 0..5 {
        attempt().await.assert_redirect_back_with_errors(&["email"]);
    }
    let page = attempt().await;
    page.assert_status(429)
        .assert_header_present("retry-after")
        .assert_see("Too many attempts. Try again in")
        .assert_see("name=\"password\"")
        .assert_dont_see("Back to the dashboard");
    Ok(())
}

/// The note stays on the page that says how long to wait, in the visitor's language on both.
#[tokio::test]
async fn the_sign_in_page_shows_the_panels_note() -> laravel::Result<()> {
    let (plain, _, _) = app(sqlite()).await?;
    plain.get("/admin/login").await.assert_dont_see("nv-callout");

    let (app, _, _) = app_with(sqlite(), |panel| {
        panel
            .login_attempts(1)
            .login_note("This is a <test> server")
            .translations(Language::Uk, r#"{ "This is a <test> server": "Це тестовий сервер" }"#)
    })
    .await?;
    app.get("/admin/login").await.assert_see("This is a <test> server");
    app.get("/admin/login")
        .header("accept-language", "uk")
        .await
        .assert_see("Це тестовий сервер");

    let attempt = || {
        app.post("/admin/login")
            .from("/admin/login")
            .form([("email", "demo@example.com"), ("password", "wrong")])
    };
    attempt().await;
    attempt().await.assert_status(429).assert_see("This is a <test> server");
    Ok(())
}

/// The address may try as many accounts as it likes; one account is still guarded, which the
/// form says under the email, in the visitor's language.
#[tokio::test]
async fn a_panel_without_a_login_limit_guards_one_account_alone() -> laravel::Result<()> {
    let (app, _, _) = app_with(sqlite(), |panel| panel.without_login_limit()).await?;
    let attempt = |email: String, password| {
        app.post("/admin/login")
            .from("/admin/login")
            .header("accept-language", "uk")
            .form([("email", email), ("password", String::from(password))])
    };
    for number in 0..7 {
        let other = attempt(format!("{number}@example.com"), "wrong").await;
        other.assert_invalid_messages(&[("email", "Ці облікові дані не збігаються з нашими записами.")]);
    }
    for _ in 0..5 {
        let wrong = attempt("demo@example.com".into(), "wrong").await;
        wrong.assert_invalid_messages(&[("email", "Ці облікові дані не збігаються з нашими записами.")]);
    }
    let throttled = attempt("demo@example.com".into(), "demo-password").await;
    throttled
        .assert_redirect_to("http://localhost/admin/login")
        .assert_guest();
    app.get("/admin/login")
        .with_cookies_from(&throttled)
        .header("accept-language", "uk")
        .await
        .assert_see("nv-email-error")
        .assert_see("Забагато спроб входу. Спробуйте знову через");
    Ok(())
}

#[tokio::test]
#[should_panic(expected = "Navis: `login_attempts(0)` allows no sign-in; give at least 1, or `.without_login_limit()`")]
async fn no_login_attempts_stop_the_application() {
    let _ = app_with(sqlite(), |panel| panel.login_attempts(0)).await;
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
        // Without resources: how resources get there, not a word about a menu's side.
        .assert_see("Add resources to the panel, and they appear in the menu.")
        .assert_dont_see("on the left");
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

/// Theme and density are forms of the user menu: the server keeps a pick in a cookie and the
/// next page is drawn by it, without the script.
#[tokio::test]
async fn theme_and_density_are_remembered_without_the_script() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let page = app.get("/admin").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("data-theme=\"light\" data-user-theme=\"system\"")
        .assert_see("<form method=\"post\" action=\"/admin/theme\" class=\"nv-menu-row\"")
        .assert_see("<button type=\"submit\" name=\"theme\" value=\"system\" role=\"menuitemradio\" aria-checked=\"true\"")
        .assert_see("<form method=\"post\" action=\"/admin/density\" class=\"nv-menu-row\"")
        .assert_see("<button type=\"submit\" name=\"density\" value=\"comfortable\" role=\"menuitemradio\" aria-checked=\"true\"");

    let theme = app
        .post("/admin/theme")
        .acting_as(&admin)
        .from("/admin/products")
        .form([("theme", "dark")])
        .await;
    theme.assert_redirect_to("/admin/products");
    let theme = theme.cookie("navis_theme").expect("the theme is kept in a cookie");
    let density = app
        .post("/admin/density")
        .acting_as(&admin)
        .from("/admin")
        .form([("density", "spacious")])
        .await;
    density.assert_redirect_to("/admin");
    let density = density
        .cookie("navis_density")
        .expect("the density is kept in a cookie");

    app.get("/admin")
        .acting_as(&admin)
        .cookie("navis_theme", &theme)
        .cookie("navis_density", &density)
        .await
        .assert_ok()
        .assert_see("data-density=\"spacious\" data-theme=\"dark\" data-user-theme=\"dark\"")
        .assert_see(
            "<button type=\"submit\" name=\"theme\" value=\"dark\" role=\"menuitemradio\" aria-checked=\"true\"",
        )
        .assert_see(
            "<button type=\"submit\" name=\"density\" value=\"spacious\" role=\"menuitemradio\" aria-checked=\"true\"",
        );
    // The sign-in page, after signing out, and a missing page keep the pick too.
    app.get("/admin/login")
        .cookie("navis_theme", &theme)
        .await
        .assert_ok()
        .assert_see("data-theme=\"dark\"");
    app.get("/admin/products/999")
        .acting_as(&admin)
        .cookie("navis_theme", &theme)
        .await
        .assert_not_found()
        .assert_see("data-theme=\"dark\"");
    Ok(())
}

/// The script sends a pick it already shows, and gets no page back; a pick the panel doesn't
/// offer is kept nowhere.
#[tokio::test]
async fn the_script_gets_no_page_and_an_unknown_pick_is_ignored() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let sent = app
        .post("/admin/density")
        .acting_as(&admin)
        .header("x-requested-with", "XMLHttpRequest")
        .form([("density", "compact")])
        .await;
    sent.assert_no_content();
    assert!(sent.cookie("navis_density").is_some());
    let unknown = app
        .post("/admin/theme")
        .acting_as(&admin)
        .from("/admin")
        .form([("theme", "neon")])
        .await;
    unknown.assert_redirect_to("/admin");
    assert!(unknown.cookie("navis_theme").is_none());
    app.get("/admin")
        .acting_as(&admin)
        .cookie("navis_theme", "neon")
        .await
        .assert_ok()
        .assert_see("data-user-theme=\"system\"");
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
    app.get("/vendor/navis-script/navis.js").await.assert_ok();
    Ok(())
}

/// An asset's URL carries the hash of the file it serves, so a browser fetches a changed file
/// after an upgrade instead of keeping the one it cached.
#[tokio::test]
async fn asset_urls_change_with_the_files() -> laravel::Result<()> {
    let (app, _, _) = app(sqlite()).await?;
    let page = app.get("/admin/login").await.assert_ok().text();
    for path in ["navis/css/navis.css", "navis-script/navis.js", "navis/img/navis-32.png"] {
        let asset = app.get(format!("/vendor/{path}")).await;
        asset.assert_ok();
        let hash = asset.header("etag").unwrap_or_default().trim_matches('"').to_owned();
        assert!(!hash.is_empty(), "{path} has no hash");
        assert!(
            page.contains(&format!("/vendor/{path}?id={hash}")),
            "{path} is not linked with its hash {hash}"
        );
    }
    Ok(())
}

/// Until the application sets its own mark, the tab and a phone's home screen show Navis's logo;
/// the application's mark is the tab's icon once it sets one.
#[tokio::test]
async fn the_tab_shows_the_logo_until_the_application_sets_a_mark() -> laravel::Result<()> {
    let (app, _, _) = app(sqlite()).await?;
    app.get("/admin/login")
        .await
        .assert_ok()
        .assert_see("rel=\"icon\" href=\"http://localhost/vendor/navis/img/navis.ico")
        .assert_see("rel=\"icon\" type=\"image/png\" href=\"http://localhost/vendor/navis/img/navis-32.png")
        .assert_see("rel=\"apple-touch-icon\" href=\"http://localhost/vendor/navis/img/navis-180.png");
    for file in ["navis.ico", "navis-32.png", "navis-180.png"] {
        app.get(format!("/vendor/navis/img/{file}")).await.assert_ok();
    }

    let mark = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 8 8'><circle cx='4' cy='4' r='4'/></svg>";
    let (app, _, _) = app_with(sqlite(), move |panel| panel.mark(mark)).await?;
    app.get("/admin/login")
        .await
        .assert_ok()
        .assert_see("rel=\"icon\" href=\"data:image/svg+xml,")
        .assert_dont_see("navis.ico")
        .assert_dont_see("apple-touch-icon");
    Ok(())
}

/// A theme reaches every page: its variables under the page's nonce, the application's
/// stylesheet after Navis's, its logo and tab icon, and the theme a user starts in.
#[tokio::test]
async fn the_theme_reaches_every_page() -> laravel::Result<()> {
    use navis::Length;
    use navis::theme::{Logo, Mode, Theme};
    let (app, admin, _) = app_with(sqlite(), |panel| {
        panel
            .theme(
                Theme::new()
                    .primary("#2563eb")
                    .default_mode(Mode::Dark)
                    .stylesheet("/css/admin.css"),
            )
            .logo(
                Logo::new("/img/logo.svg")
                    .dark("/img/logo-dark.svg")
                    .height(Length::rem(2.0)),
            )
            .favicon("/favicon.svg")
    })
    .await?;
    for page in [app.get("/admin/login").await, app.get("/admin").acting_as(&admin).await] {
        page.assert_ok()
            .assert_see("<style nonce=\"")
            .assert_see(":root{--nv-brand:#2563eb;--nv-frame:")
            .assert_see("<link rel=\"stylesheet\" href=\"/css/admin.css\">")
            .assert_see("src=\"/img/logo.svg\"")
            .assert_see("src=\"/img/logo-dark.svg\"")
            .assert_see("height: 2rem")
            .assert_see("<link rel=\"icon\" href=\"/favicon.svg\">")
            .assert_see("data-theme=\"dark\" data-user-theme=\"dark\"");
    }

    // Navis's own look sends no style of its own.
    let (plain, _, _) = support::app(sqlite()).await?;
    plain
        .get("/admin/login")
        .await
        .assert_ok()
        .assert_dont_see("<style nonce");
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

/// The user menu's forms, sent without the script, go back to the panel's page they were sent
/// from (the column manager's too, see `columns.rs`), with its address; never to another site, and to the
/// panel's home when the browser doesn't say where it came from.
#[tokio::test]
async fn the_menus_forms_go_back_only_inside_the_panel() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let forms: [(&str, [(&str, &str); 1]); 3] = [
        ("/admin/theme", [("theme", "dark")]),
        ("/admin/density", [("density", "compact")]),
        ("/admin/language", [("lang", "uk")]),
    ];
    for (action, form) in forms {
        app.post(action)
            .acting_as(&admin)
            .from("/admin/products?search=rope&page=2")
            .form(form)
            .await
            .assert_redirect_to("/admin/products?search=rope&page=2");
        for elsewhere in [
            "https://evil.example/phish",
            "//evil.example/admin",
            "/administrator",
            "/",
        ] {
            app.post(action)
                .acting_as(&admin)
                .header("referer", elsewhere)
                .form(form)
                .await
                .assert_redirect_to("/admin/");
        }
        app.post(action)
            .acting_as(&admin)
            .form(form)
            .await
            .assert_redirect_to("/admin/");
    }
    Ok(())
}

/// Notices pop up in the middle under the top bar, and at the foot of a narrow window,
/// unless the panel puts them elsewhere.
#[tokio::test]
async fn notices_pop_up_where_the_panel_says() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("class=\"nv-notifications\" popover=\"manual\" data-position=\"top-end\" data-narrow-foot role");

    let (app, admin, _) = app_with(sqlite(), |panel| {
        panel.notice_position(navis::NoticePosition::BottomCenter)
    })
    .await?;
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_see("data-position=\"bottom-center\" role");
    Ok(())
}

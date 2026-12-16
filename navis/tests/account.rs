//! The user's own account: a forgotten password, the profile page.

mod support;

use laravel::hash::Password;
use laravel::mail;
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use navis::auth::{EmailChanged, ResetLinkEmail};
use navis::{Done, InputForm, PageContext, Panel};
use support::{User, app, app_with, sqlite};

/// The test application with "Forgot your password?".
async fn with_reset() -> laravel::Result<(Application, User, User)> {
    app_with(sqlite(), Panel::password_reset).await
}

/// Signs in with `password` as the admin: the answer is a redirect to the panel when it is
/// right.
async fn sign_in(app: &Application, password: &str) -> TestResponse {
    app.post("/admin/login")
        .header("referer", "http://localhost/admin/login")
        .form([("email", "demo@example.com"), ("password", password)])
        .await
}

/// Asks for a reset link for `email` and gives back the path of the link the mail holds, when
/// one was sent.
async fn reset_link(app: &Application, email: &str) -> Option<String> {
    let mail = app.scope(async || mail::fake()).await;
    app.post("/admin/forgot-password")
        .header("referer", "http://localhost/admin/forgot-password")
        .form([("email", email)])
        .await
        .assert_redirect_to("/admin/forgot-password")
        .assert_session_missing("errors");
    let queued = mail.queued::<ResetLinkEmail>().into_iter().next()?;
    assert!(queued.has_to(email));
    let url = queued.mailable().url.clone();
    let path = url.strip_prefix("http://localhost").expect("the link is the panel's");
    assert!(path.starts_with("/admin/reset-password/"), "{path}");
    assert!(queued.text().is_some_and(|text| text.contains(&url)));
    Some(path.to_owned())
}

/// Sends a new password on the reset page at `link`, for `email`.
async fn reset(app: &Application, link: &str, email: &str, password: &str) -> TestResponse {
    let action = link.split('?').next().unwrap_or(link);
    app.post(action)
        .header("referer", format!("http://localhost{link}"))
        .form([
            ("email", email),
            ("password", password),
            ("password_confirmation", password),
        ])
        .await
}

#[tokio::test]
async fn the_sign_in_page_offers_a_reset_only_when_the_panel_does() -> laravel::Result<()> {
    let (app, _, _) = app(sqlite()).await?;
    app.get("/admin/login")
        .await
        .assert_ok()
        .assert_dont_see("Forgot your password?");
    app.get("/admin/forgot-password")
        .await
        .assert_redirect_to("/admin/login");

    let (app, _, _) = with_reset().await?;
    app.get("/admin/login")
        .await
        .assert_see("href=\"/admin/forgot-password\"")
        .assert_see("Forgot your password?");
    app.get("/admin/forgot-password")
        .await
        .assert_ok()
        .assert_see("name=\"email\"")
        .assert_see("Send reset link");
    Ok(())
}

#[tokio::test]
async fn a_reset_link_changes_the_password_once() -> laravel::Result<()> {
    let (app, _, _) = with_reset().await?;
    let link = reset_link(&app, "demo@example.com").await.expect("a link is sent");

    // The link's page has the address filled in.
    app.get(&link)
        .await
        .assert_ok()
        .assert_see("value=\"demo@example.com\"")
        .assert_see("Choose a new password");

    // A new password that breaks the rules goes back, and the token still works.
    app.post(link.split('?').next().unwrap_or(&link))
        .header("referer", format!("http://localhost{link}"))
        .form([
            ("email", "demo@example.com"),
            ("password", "short"),
            ("password_confirmation", "other"),
        ])
        .await
        .assert_redirect_back()
        .assert_invalid(&["password"]);

    let done = reset(&app, &link, "demo@example.com", "a-new-password").await;
    done.assert_redirect_to("/admin/login").assert_session_missing("errors");
    app.get("/admin/login")
        .with_cookies_from(&done)
        .await
        .assert_see("Your password is changed. Sign in with the new one.");
    sign_in(&app, "demo-password").await.assert_invalid(&["email"]);
    sign_in(&app, "a-new-password").await.assert_redirect_to("/admin/");

    // A used link doesn't work again.
    app.get(&link).await.assert_see("This link doesn&#039;t work");
    reset(&app, &link, "demo@example.com", "another-password")
        .await
        .assert_invalid(&["email"]);
    sign_in(&app, "a-new-password").await.assert_redirect_to("/admin/");
    Ok(())
}

#[tokio::test]
async fn the_reset_request_doesnt_tell_which_addresses_have_an_account() -> laravel::Result<()> {
    let (app, _, _) = with_reset().await?;
    let mail = app.scope(async || mail::fake()).await;
    let mut answers = Vec::new();
    // The admin, nobody, and a customer who may not enter the panel.
    for (at, email) in ["demo@example.com", "nobody@example.com", "customer@example.com"]
        .into_iter()
        .enumerate()
    {
        let started = std::time::Instant::now();
        let answer = app
            .post("/admin/forgot-password")
            .with_ip([10, 0, 0, u8::try_from(at).unwrap_or(0)])
            .header("referer", "http://localhost/admin/forgot-password")
            .form([("email", email)])
            .await;
        assert!(started.elapsed() >= std::time::Duration::from_millis(300), "{email}");
        answer
            .assert_redirect_to("/admin/forgot-password")
            .assert_session_missing("errors");
        answers.push(answer);
    }
    mail.assert_queued_times::<ResetLinkEmail>(1);
    assert!(mail.queued::<ResetLinkEmail>()[0].has_to("demo@example.com"));
    for answer in &answers {
        app.get("/admin/forgot-password")
            .with_cookies_from(answer)
            .await
            .assert_see("If that address has an account, a link to choose a new password is on its way.");
    }
    Ok(())
}

#[tokio::test]
async fn a_bad_or_expired_link_says_it_doesnt_work() -> laravel::Result<()> {
    let (app, _, _) = with_reset().await?;
    app.get("/admin/reset-password/not-a-token?email=demo@example.com")
        .await
        .assert_ok()
        .assert_see("This link doesn&#039;t work")
        .assert_see("href=\"/admin/forgot-password\"");
    reset(
        &app,
        "/admin/reset-password/not-a-token?email=demo@example.com",
        "demo@example.com",
        "a-new-password",
    )
    .await
    .assert_invalid(&["email"]);

    let link = reset_link(&app, "demo@example.com").await.expect("a link is sent");
    app.travel(61.minutes());
    app.get(&link).await.assert_see("This link doesn&#039;t work");
    reset(&app, &link, "demo@example.com", "a-new-password")
        .await
        .assert_invalid(&["email"]);
    sign_in(&app, "demo-password").await.assert_redirect_to("/admin/");
    Ok(())
}

#[tokio::test]
async fn asking_for_links_too_often_waits() -> laravel::Result<()> {
    let (app, _, _) = with_reset().await?;
    let ask = || {
        app.post("/admin/forgot-password")
            .header("referer", "http://localhost/admin/forgot-password")
            .form([("email", "nobody@example.com")])
    };
    ask().await.assert_session_missing("errors");
    ask().await.assert_session_missing("errors");
    let third = ask().await;
    third.assert_invalid(&["email"]);
    app.get("/admin/forgot-password")
        .with_cookies_from(&third)
        .await
        .assert_see("Too many attempts. Try again in");
    Ok(())
}

#[tokio::test]
async fn the_profile_page_changes_the_password() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_see("href=\"/admin/profile\"");
    app.get("/admin/profile")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Demo Admin")
        .assert_see("demo@example.com")
        .assert_see("value=\"change-password\"")
        .assert_see("value=\"sign-out-other-devices\"")
        .assert_see("autocomplete=\"current-password\"");

    let change = |current: &'static str| {
        app.post("/admin/profile")
            .acting_as(&admin)
            .header("referer", "http://localhost/admin/profile")
            .form([
                ("_form", "change-password"),
                ("current_password", current),
                ("password", "a-new-password"),
                ("password_confirmation", "a-new-password"),
            ])
    };
    let wrong = change("not-my-password").await;
    wrong
        .assert_redirect_back()
        .assert_invalid_in("change-password", &["current_password"]);
    app.get("/admin/profile")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .with_cookies_from(&wrong)
        .await
        .assert_see("Пароль неправильний.");
    sign_in(&app, "demo-password").await.assert_redirect_to("/admin/");

    change("demo-password")
        .await
        .assert_redirect_to("/admin/profile")
        .assert_session_missing("errors");
    sign_in(&app, "demo-password").await.assert_invalid(&["email"]);
    sign_in(&app, "a-new-password").await.assert_redirect_to("/admin/");
    Ok(())
}

#[tokio::test]
async fn signing_out_other_devices_asks_for_the_password() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let sign_out = |password: &'static str| {
        app.post("/admin/profile")
            .acting_as(&admin)
            .header("referer", "http://localhost/admin/profile")
            .form([("_form", "sign-out-other-devices"), ("current_password", password)])
    };
    sign_out("not-my-password")
        .await
        .assert_invalid_in("sign-out-other-devices", &["current_password"]);
    // Signed in on another device too.
    let elsewhere = sign_in(&app, "demo-password").await;
    elsewhere.assert_redirect_to("/admin/");
    app.get("/admin/").with_cookies_from(&elsewhere).await.assert_ok();
    sign_out("demo-password")
        .await
        .assert_redirect_to("/admin/profile")
        .assert_session_missing("errors");
    app.get("/admin/")
        .with_cookies_from(&elsewhere)
        .await
        .assert_redirect_to("/admin/login");
    // The password stays.
    sign_in(&app, "demo-password").await.assert_redirect_to("/admin/");
    Ok(())
}

#[tokio::test]
async fn wrong_current_passwords_are_limited() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let send = |password: &'static str| {
        app.post("/admin/profile")
            .acting_as(&admin)
            .header("referer", "http://localhost/admin/profile")
            .form([("_form", "sign-out-other-devices"), ("current_password", password)])
    };
    for _ in 0..5 {
        send("not-my-password")
            .await
            .assert_invalid_in("sign-out-other-devices", &["current_password"]);
    }
    // Even the right one waits now.
    let waiting = send("demo-password").await;
    waiting.assert_invalid_in("sign-out-other-devices", &["current_password"]);
    app.get("/admin/profile")
        .acting_as(&admin)
        .with_cookies_from(&waiting)
        .await
        .assert_see("Too many attempts. Try again in");
    Ok(())
}

/// What the test application's profile form sends.
#[laravel::input]
#[validate(authenticated)]
#[derive(navis::Fields)]
pub struct UpdateProfile {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required, current_password)]
    current_password: Password,
}

async fn update_profile(cx: PageContext<User>, input: UpdateProfile) -> navis::Result<Done> {
    let mut user = cx.user().clone();
    update!(user {
        name: input.name,
        email: input.email
    })
    .await?;
    Ok(Done::notice("Profile saved."))
}

#[tokio::test]
async fn the_applications_form_saves_the_details_and_tells_the_old_address() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| {
        panel.profile(|user: &User| {
            InputForm::new()
                .run(update_profile)
                .fill(user)
                .field(UpdateProfile::name)
                .field(UpdateProfile::email)
                .field(UpdateProfile::current_password)
                .helper("Needed to change your email.")
        })
    })
    .await?;
    app.get("/admin/profile")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("value=\"details\"")
        .assert_see("value=\"Demo Admin\"")
        .assert_see("Needed to change your email.");

    let mail = app.scope(async || mail::fake()).await;
    app.post("/admin/profile")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/profile")
        .form([
            ("_form", "details"),
            ("name", "Dana Admin"),
            ("email", "dana@example.com"),
            ("current_password", "not-my-password"),
        ])
        .await
        .assert_invalid_in("details", &["current_password"]);
    mail.assert_nothing_sent();

    // A step's "Next" saves nothing, so it tells nobody.
    app.post("/admin/profile")
        .acting_as(&admin)
        .header("precognition", "true")
        .header("precognition-validate-only", "name,email")
        .form([("_form", "details"), ("name", "Dana"), ("email", "dana@example.com")])
        .await
        .assert_no_content();
    mail.assert_nothing_sent();

    app.post("/admin/profile")
        .acting_as(&admin)
        .header("referer", "http://localhost/admin/profile")
        .form([
            ("_form", "details"),
            ("name", "Dana Admin"),
            ("email", "dana@example.com"),
            ("current_password", "demo-password"),
        ])
        .await
        .assert_redirect_to("/admin/profile");
    app.assert_database_has(
        "users",
        serde_json::json!({ "name": "Dana Admin", "email": "dana@example.com" }),
    )
    .await;
    mail.assert_queued_times::<EmailChanged>(1);
    let told = &mail.queued::<EmailChanged>()[0];
    assert!(told.has_to("demo@example.com"));
    assert_eq!(told.mailable().new, "dana@example.com");
    Ok(())
}

#[tokio::test]
async fn a_panel_without_a_profile_has_no_page_and_no_link() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), Panel::without_profile).await?;
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_dont_see("href=\"/admin/profile\"");
    app.get("/admin/profile").acting_as(&admin).await.assert_not_found();
    Ok(())
}

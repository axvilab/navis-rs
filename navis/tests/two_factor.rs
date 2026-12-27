//! Signing in to the panel with a second factor: the framework's, on the application's own page.
//! A test binary of its own: the page the application marks is found by its crate.

mod support;

use laravel::auth::{
    Authenticatable, EmailVerification, MustVerifyEmail, RememberToken, TwoFactor, TwoFactorCredentials,
};
use laravel::crypt::Encrypted;
use laravel::hash::{Password, PasswordHash};
use laravel::model::{self, create, model};
use laravel::prelude::*;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use navis::{Panel, PanelUser};

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct Member {
    pub id: i64,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    pub is_admin: bool,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[serde(skip)]
    pub two_factor: Option<Encrypted<TwoFactorCredentials>>,
}

impl PanelUser for Member {
    fn name(&self) -> String {
        self.email.clone()
    }
    fn email(&self) -> String {
        self.email.clone()
    }
    fn can_access_panel(&self) -> bool {
        self.is_admin
    }
}

#[laravel::auth::page(two_factor_challenge)]
async fn show_challenge(two_factor: TwoFactor<Member>) -> laravel::Result<String> {
    let waiting = two_factor.challenged_user().await?;
    Ok(waiting.map_or("nobody".into(), |user| format!("code of {}", user.email)))
}

#[laravel::auth::page(verify_email)]
async fn verify_email(verification: EmailVerification<Member>) -> laravel::Result<Redirect> {
    verification.verify().await?;
    Ok(Redirect::to("/admin"))
}

#[laravel::input]
#[validate(anyone)]
struct Challenge {
    #[validate(required)]
    code: Password,
}

async fn challenge(two_factor: TwoFactor<Member>, form: Valid<Challenge>) -> laravel::Result<Redirect> {
    two_factor.challenge(&form.code).await?;
    Ok(Redirect::intended(show_challenge, ()))
}

/// The panel with an admin and a customer, both with a second factor.
async fn app() -> laravel::Result<(Application, Member, TwoFactorCredentials)> {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(|config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", support::sqlite());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<Member>>()
                .discover(env!("CARGO_CRATE_NAME"));
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/two-factor-challenge", show_challenge);
                route.post("/two-factor-challenge", challenge);
                route.get("/verify-email/{id}/{hash}", verify_email);
            });
        })
        .with_providers(|providers| {
            providers.add(Panel::<Member>::new().email_verification());
        })
        .create();
    let credentials = TwoFactorCredentials::generate()?;
    let admin = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("members", |table| {
                        table.id();
                        table.string("email");
                        table.timestamp("email_verified_at").nullable();
                        table.boolean("is_admin");
                        table.string("password");
                        table.remember_token();
                        table.text("two_factor").nullable();
                    })
                    .await
            })
            .await?;
            for (email, is_admin) in [("admin@example.com", true), ("customer@example.com", false)] {
                create!(Member {
                    email: email,
                    email_verified_at: Some(Timestamp::now()),
                    is_admin: is_admin,
                    password: "secret-password",
                    two_factor: &credentials,
                })
                .await?;
            }
            Member::query().first_or_fail().await
        })
        .await?;
    Ok((app, admin, credentials))
}

async fn password(app: &Application, email: &str, remember: bool) -> TestResponse {
    let mut form = vec![("email", email), ("password", "secret-password")];
    if remember {
        form.push(("remember", "1"));
    }
    app.post("/admin/login").from("/admin/login").form(form).await
}

async fn code(app: &Application, after: &TestResponse, code: &str) -> TestResponse {
    app.post("/two-factor-challenge")
        .from("/two-factor-challenge")
        .with_cookies_from(after)
        .form([("code", code)])
        .await
}

#[tokio::test]
async fn the_password_alone_opens_no_page_of_the_panel() -> laravel::Result<()> {
    let (app, admin, credentials) = app().await?;
    let asked = password(&app, "admin@example.com", true).await;
    asked
        .assert_redirect_to("/two-factor-challenge")
        .assert_guest()
        .assert_cookie_missing("remember_web");
    app.get("/two-factor-challenge")
        .with_cookies_from(&asked)
        .await
        .assert_see("code of admin@example.com");
    for page in ["/admin", "/admin/profile"] {
        app.get(page)
            .with_cookies_from(&asked)
            .await
            .assert_redirect_to("/admin/login")
            .assert_guest();
    }
    for wrong in ["", "000000x"] {
        code(&app, &asked, wrong)
            .await
            .assert_redirect_back_with_errors(&["code"])
            .assert_guest();
    }
    let signed_in = code(&app, &asked, &credentials.current_code()).await;
    signed_in
        .assert_authenticated_as(&admin)
        .assert_cookie_present("remember_web");
    app.get("/admin/profile")
        .with_cookies_from(&signed_in)
        .await
        .assert_ok();
    Ok(())
}

#[tokio::test]
async fn the_code_leads_back_to_the_page_asked_for() -> laravel::Result<()> {
    let (app, _, credentials) = app().await?;
    let guest = app.get("/admin/profile").await;
    let asked = app
        .post("/admin/login")
        .with_cookies_from(&guest)
        .form([("email", "admin@example.com"), ("password", "secret-password")])
        .await;
    code(&app, &asked, &credentials.current_code())
        .await
        .assert_redirect_to("/admin/profile")
        .assert_cookie_missing("remember_web");
    Ok(())
}

#[tokio::test]
async fn a_code_works_once_and_a_recovery_code_too() -> laravel::Result<()> {
    let (app, _, credentials) = app().await?;
    app.freeze_time();
    for used in [credentials.current_code(), credentials.recovery_codes()[0].clone()] {
        let asked = password(&app, "admin@example.com", false).await;
        code(&app, &asked, &used).await.assert_authenticated();
        let asked = password(&app, "admin@example.com", false).await;
        code(&app, &asked, &used)
            .await
            .assert_redirect_back_with_errors(&["code"])
            .assert_guest();
    }
    Ok(())
}

#[tokio::test]
async fn a_late_code_signs_nobody_in() -> laravel::Result<()> {
    let (app, _, credentials) = app().await?;
    let asked = password(&app, "admin@example.com", false).await;
    app.travel(11.minutes());
    code(&app, &asked, &credentials.current_code()).await.assert_guest();
    Ok(())
}

#[tokio::test]
async fn too_many_codes_wait_even_after_the_password_again() -> laravel::Result<()> {
    let (app, _, credentials) = app().await?;
    app.freeze_time();
    let asked = password(&app, "admin@example.com", false).await;
    for _ in 0..5 {
        code(&app, &asked, "wrong").await.assert_guest();
    }
    let again = password(&app, "admin@example.com", false).await;
    code(&app, &again, &credentials.current_code())
        .await
        .assert_invalid_messages(&[("code", "Too many attempts.")])
        .assert_guest();
    Ok(())
}

/// Whoever may not enter isn't asked for a code, which would tell that the account exists.
#[tokio::test]
async fn a_customer_is_not_asked_for_a_code() -> laravel::Result<()> {
    let (app, ..) = app().await?;
    password(&app, "customer@example.com", false)
        .await
        .assert_redirect_back_with_errors(&["email"])
        .assert_guest();
    Ok(())
}

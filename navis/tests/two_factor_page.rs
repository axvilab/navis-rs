//! The panel's own second factor: turning it on and off in the profile, and the page that asks for
//! the code. A test binary of its own: the application takes the panel's marked page here, and one
//! of its own in `two_factor.rs`.

mod support;

use laravel::auth::{Auth, Authenticatable, RememberToken, TwoFactorCredentials};
use laravel::crypt::Encrypted;
use laravel::hash::{Password, PasswordHash};
use laravel::model::{self, create, model};
use laravel::prelude::*;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use navis::{Language, Panel, PanelUser};

const CHALLENGE: &str = "/admin/two-factor-challenge";

#[model]
#[derive(Authenticatable)]
pub struct Member {
    pub id: i64,
    pub email: String,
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

#[laravel::input]
#[validate(anyone)]
struct SignIn {
    #[validate(required)]
    email: String,
    #[validate(required)]
    password: Password,
}

/// The application's own sign-in, for everyone.
async fn sign_in(auth: Auth<Member>, form: Valid<SignIn>) -> laravel::Result<Redirect> {
    auth.attempt(&form.email, &form.password).await?;
    Ok(Redirect::to("/account"))
}

async fn app() -> laravel::Result<Application> {
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(|config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", support::sqlite());
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<Member>>().discover("navis");
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.post("/sign-in", sign_in);
            });
        })
        .with_providers(|providers| {
            providers.add(
                Panel::<Member>::new()
                    .languages([Language::En, Language::Uk])
                    .two_factor(),
            );
        })
        .create();
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("members", |table| {
                    table.id();
                    table.string("email");
                    table.boolean("is_admin");
                    table.string("password");
                    table.remember_token();
                    table.text("two_factor").nullable();
                })
                .await
        })
        .await
    })
    .await?;
    Ok(app)
}

async fn member(
    app: &Application,
    is_admin: bool,
    two_factor: Option<&TwoFactorCredentials>,
) -> laravel::Result<Member> {
    app.scope(async || {
        let mut member = create!(Member {
            email: "ann@example.com",
            is_admin: is_admin,
            password: "secret-password",
        })
        .await?;
        if let Some(credentials) = two_factor {
            model::update!(member {
                two_factor: credentials
            })
            .await?;
        }
        Ok(member)
    })
    .await
}

async fn fresh(app: &Application, member: &Member) -> laravel::Result<Member> {
    app.scope(async || Member::find_or_fail(member.id).await).await
}

/// Sends a form of the profile page.
async fn profile(
    app: &Application,
    user: &Member,
    after: Option<&TestResponse>,
    form: &[(&str, &str)],
) -> TestResponse {
    let request = app.post("/admin/profile").from("/admin/profile").acting_as(user);
    let request = match after {
        Some(after) => request.with_cookies_from(after),
        None => request,
    };
    request.form(form.to_vec()).await
}

async fn open_profile(app: &Application, user: &Member, after: &TestResponse) -> TestResponse {
    app.get("/admin/profile").acting_as(user).with_cookies_from(after).await
}

async fn password(app: &Application, at: &str) -> TestResponse {
    app.post(at)
        .from("/admin/login")
        .form([("email", "ann@example.com"), ("password", "secret-password")])
        .await
}

async fn code(app: &Application, after: &TestResponse, code: &str) -> TestResponse {
    app.post(CHALLENGE)
        .from(CHALLENGE)
        .with_cookies_from(after)
        .form([("code", code)])
        .await
}

#[tokio::test]
async fn a_user_turns_it_on_with_their_app() -> laravel::Result<()> {
    let app = app().await?;
    let ann = member(&app, true, None).await?;
    app.get("/admin/profile")
        .acting_as(&ann)
        .await
        .assert_see("Two-factor authentication (2FA)")
        .assert_see("Set up")
        .assert_dont_see("Turn off");

    // An open session alone doesn't start it.
    profile(
        &app,
        &ann,
        None,
        &[("_form", "two-factor-set-up"), ("current_password", "wrong")],
    )
    .await
    .assert_invalid_in("two-factor-set-up", &["current_password"]);

    let started = profile(
        &app,
        &ann,
        None,
        &[("_form", "two-factor-set-up"), ("current_password", "secret-password")],
    )
    .await;
    started.assert_redirect_to("/admin/profile");
    let shown = open_profile(&app, &ann, &started).await;
    shown
        .assert_see("nv-qr-code")
        .assert_see("<svg")
        .assert_see("autocomplete=\"one-time-code\"")
        .assert_dont_see("Set up<");
    assert!(
        !fresh(&app, &ann).await?.two_factor.is_some(),
        "nothing is on before a code"
    );

    profile(
        &app,
        &ann,
        Some(&started),
        &[("_form", "two-factor-turn-on"), ("code", "nonsense")],
    )
    .await
    .assert_invalid_in("two-factor-turn-on", &["code"]);
    let app_code = started.two_factor_code();
    let on = profile(
        &app,
        &ann,
        Some(&started),
        &[("_form", "two-factor-turn-on"), ("code", &app_code)],
    )
    .await;
    on.assert_redirect_to("/admin/profile");

    let ann = fresh(&app, &ann).await?;
    let codes = ann.two_factor.as_ref().expect("it is on").recovery_codes().to_vec();
    assert_eq!(codes.len(), 8);
    let once = open_profile(&app, &ann, &on).await;
    once.assert_header("cache-control", "no-store")
        .assert_see("Save your recovery codes now")
        .assert_see(&codes[0])
        .assert_see(&codes[7])
        .assert_dont_see("Turn off");
    open_profile(&app, &ann, &once)
        .await
        .assert_see("Recovery codes left")
        .assert_dont_see(&codes[0]);
    Ok(())
}

#[tokio::test]
async fn setting_up_can_be_given_up() -> laravel::Result<()> {
    let app = app().await?;
    let ann = member(&app, true, None).await?;
    let started = profile(
        &app,
        &ann,
        None,
        &[("_form", "two-factor-set-up"), ("current_password", "secret-password")],
    )
    .await;
    let given_up = profile(&app, &ann, Some(&started), &[("_form", "two-factor-cancel")]).await;
    open_profile(&app, &ann, &given_up)
        .await
        .assert_see("Set up")
        .assert_dont_see("nv-qr-code");
    Ok(())
}

#[tokio::test]
async fn new_codes_and_turning_it_off_take_the_password() -> laravel::Result<()> {
    let app = app().await?;
    let credentials = TwoFactorCredentials::generate()?;
    let ann = member(&app, true, Some(&credentials)).await?;
    for form in ["two-factor-new-codes", "two-factor-turn-off"] {
        profile(&app, &ann, None, &[("_form", form), ("current_password", "wrong")])
            .await
            .assert_invalid_in(form, &["current_password"]);
    }
    // The button that gives up setting it up isn't on the page, and can't turn it off.
    profile(&app, &ann, None, &[("_form", "two-factor-cancel")])
        .await
        .assert_not_found();
    assert!(fresh(&app, &ann).await?.two_factor.is_some());

    let made = profile(
        &app,
        &ann,
        None,
        &[
            ("_form", "two-factor-new-codes"),
            ("current_password", "secret-password"),
        ],
    )
    .await;
    let ann = fresh(&app, &ann).await?;
    let codes = ann.two_factor.as_ref().expect("still on").recovery_codes().to_vec();
    assert_ne!(codes, credentials.recovery_codes());
    open_profile(&app, &ann, &made).await.assert_see(&codes[0]);

    profile(
        &app,
        &ann,
        None,
        &[
            ("_form", "two-factor-turn-off"),
            ("current_password", "secret-password"),
        ],
    )
    .await
    .assert_redirect_to("/admin/profile");
    assert!(!fresh(&app, &ann).await?.two_factor.is_some());
    Ok(())
}

#[tokio::test]
async fn signing_in_asks_for_the_code_on_a_page_of_the_panel() -> laravel::Result<()> {
    let app = app().await?;
    let credentials = TwoFactorCredentials::generate()?;
    let ann = member(&app, true, Some(&credentials)).await?;
    let guest = app.get("/admin/profile").await;
    let asked = app
        .post("/admin/login")
        .with_cookies_from(&guest)
        .form([
            ("email", "ann@example.com"),
            ("password", "secret-password"),
            ("remember", "1"),
        ])
        .await;
    asked.assert_redirect_to(CHALLENGE).assert_guest();
    app.get(CHALLENGE)
        .with_cookies_from(&asked)
        .await
        .assert_ok()
        .assert_header("cache-control", "no-store")
        .assert_see("Authentication code")
        .assert_see("name=\"code\"");
    app.get("/admin/profile")
        .with_cookies_from(&asked)
        .await
        .assert_redirect_to("/admin/login");
    for wrong in ["", "nonsense"] {
        code(&app, &asked, wrong)
            .await
            .assert_redirect_back_with_errors(&["code"])
            .assert_guest();
    }
    let inside = code(&app, &asked, &credentials.current_code()).await;
    inside
        .assert_redirect_to("/admin/profile")
        .assert_authenticated_as(&ann)
        .assert_cookie_present("remember_web");
    // Signed in, there is nothing left to ask.
    app.get(CHALLENGE)
        .with_cookies_from(&inside)
        .await
        .assert_redirect_to("/admin/");
    Ok(())
}

#[tokio::test]
async fn a_recovery_code_signs_in_once() -> laravel::Result<()> {
    let app = app().await?;
    let credentials = TwoFactorCredentials::generate()?;
    member(&app, true, Some(&credentials)).await?;
    let recovery = credentials.recovery_codes()[0].clone();
    let asked = password(&app, "/admin/login").await;
    code(&app, &asked, &recovery)
        .await
        .assert_redirect_to("/admin/")
        .assert_authenticated();
    let asked = password(&app, "/admin/login").await;
    code(&app, &asked, &recovery)
        .await
        .assert_redirect_back_with_errors(&["code"])
        .assert_guest();
    Ok(())
}

#[tokio::test]
async fn a_late_code_leads_back_to_the_password() -> laravel::Result<()> {
    let app = app().await?;
    let credentials = TwoFactorCredentials::generate()?;
    member(&app, true, Some(&credentials)).await?;
    app.get(CHALLENGE).await.assert_redirect_to("/admin/login");
    let asked = password(&app, "/admin/login").await;
    app.travel(11.minutes());
    let late = code(&app, &asked, &credentials.current_code()).await;
    late.assert_redirect_to("/admin/login").assert_guest();
    app.get("/admin/login")
        .with_cookies_from(&late)
        .await
        .assert_see("Your login has expired.");
    Ok(())
}

/// The mark makes it the page of the application's own sign-in too, whose users needn't be the
/// panel's.
#[tokio::test]
async fn the_application_s_own_sign_in_uses_the_page() -> laravel::Result<()> {
    let app = app().await?;
    let credentials = TwoFactorCredentials::generate()?;
    let customer = member(&app, false, Some(&credentials)).await?;
    let asked = password(&app, "/sign-in").await;
    asked.assert_redirect_to(CHALLENGE).assert_guest();
    code(&app, &asked, &credentials.current_code())
        .await
        .assert_redirect_to("/")
        .assert_authenticated_as(&customer);
    Ok(())
}

#[tokio::test]
async fn the_page_speaks_the_reader_s_language() -> laravel::Result<()> {
    let app = app().await?;
    let credentials = TwoFactorCredentials::generate()?;
    member(&app, true, Some(&credentials)).await?;
    let asked = password(&app, "/admin/login").await;
    app.get(CHALLENGE)
        .with_cookies_from(&asked)
        .header("accept-language", "uk")
        .await
        .assert_see("Введіть код")
        .assert_see("Код підтвердження");
    Ok(())
}

/// Whoever is signed in elsewhere, a thief among them, is out once it is turned on.
#[tokio::test]
async fn turning_it_on_signs_other_devices_out() -> laravel::Result<()> {
    let app = app().await?;
    let ann = member(&app, true, None).await?;
    let elsewhere = app
        .post("/admin/login")
        .form([
            ("email", "ann@example.com"),
            ("password", "secret-password"),
            ("remember", "1"),
        ])
        .await;
    elsewhere.assert_authenticated_as(&ann);
    let here = password(&app, "/admin/login").await;
    let send = async |after: &TestResponse, form: &[(&str, &str)]| {
        app.post("/admin/profile")
            .from("/admin/profile")
            .with_cookies_from(after)
            .form(form.to_vec())
            .await
    };
    let started = send(
        &here,
        &[("_form", "two-factor-set-up"), ("current_password", "secret-password")],
    )
    .await;
    let on = send(
        &started,
        &[("_form", "two-factor-turn-on"), ("code", &started.two_factor_code())],
    )
    .await;
    app.get("/admin/profile").with_cookies_from(&on).await.assert_ok();
    app.get("/admin/profile")
        .with_cookies_from(&elsewhere)
        .await
        .assert_redirect_to("/admin/login")
        .assert_guest();
    Ok(())
}

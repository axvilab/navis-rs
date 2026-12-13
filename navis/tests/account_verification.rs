//! A panel that lets in only users who have verified their email address.

use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken};
use laravel::config::database::ConnectionConfig;
use laravel::hash::PasswordHash;
use laravel::mail;
use laravel::model::{self, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use navis::Panel;
use navis::auth::VerifyEmail;

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl navis::PanelUser for User {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn email(&self) -> String {
        self.email.clone()
    }
    fn can_access_panel(&self) -> bool {
        true
    }
}

/// The application's own page for the framework's verification links, which the framework asks
/// of every application whose users verify their email; the panel's links go to its own.
#[laravel::auth::page(verify_email)]
async fn verify_page(verification: laravel::auth::EmailVerification<User>) -> laravel::Result<laravel::http::Redirect> {
    verification.verify().await?;
    Ok(laravel::http::Redirect::to("/"))
}

/// The panel with email verification, a user who has verified their address and one who
/// hasn't.
async fn app() -> laravel::Result<(Application, User, User)> {
    let mut connection = ConnectionConfig::new("sqlite::memory:");
    connection.max_connections = 1;
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>().discover(env!("CARGO_CRATE_NAME"));
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/verify-email/{id}/{hash}", verify_page);
            });
        })
        .with_providers(|providers| {
            providers.add(Panel::<User>::new().email_verification());
        })
        .create();
    let users = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("users", |table| {
                        table.id();
                        table.string("name");
                        table.string("email").unique();
                        table.timestamp("email_verified_at").nullable();
                        table.string("password");
                        table.remember_token();
                        table.timestamps();
                    })
                    .await
            })
            .await?;
            let verified = create!(User {
                name: "Vera Verified",
                email: "vera@example.com",
                email_verified_at: Some(Timestamp::now()),
                password: "demo-password",
            })
            .await?;
            let unverified = create!(User {
                name: "Uma Unverified",
                email: "uma@example.com",
                password: "demo-password",
            })
            .await?;
            Ok::<_, laravel::Error>((verified, unverified))
        })
        .await?;
    Ok((app, users.0, users.1))
}

/// Signs in as `email`: the answer holds the session.
async fn sign_in(app: &Application, email: &str) -> TestResponse {
    app.post("/admin/login")
        .header("referer", "http://localhost/admin/login")
        .form([("email", email), ("password", "demo-password")])
        .await
}

/// Opens the page that asks to verify the address in `session` and gives back the path of the
/// link the mail it sends holds.
async fn verification_link(app: &Application, session: &TestResponse) -> String {
    let mail = app.scope(async || mail::fake()).await;
    app.get("/admin/verify-email")
        .with_cookies_from(session)
        .await
        .assert_ok()
        .assert_see("uma@example.com")
        .assert_see("action=\"/admin/verify-email\"")
        .assert_see("action=\"/admin/logout\"");
    let queued = mail.queued::<VerifyEmail>();
    let queued = queued.first().expect("a link is sent");
    assert!(queued.has_to("uma@example.com"));
    assert_eq!(queued.subject(), "Verify your email address");
    let url = queued.mailable().url.clone();
    assert!(queued.text().is_some_and(|text| text.contains("60 minutes")));
    url.strip_prefix("http://localhost")
        .expect("the link is the panel's")
        .to_owned()
}

/// Whether the user `id` has verified their address.
async fn verified(app: &Application, id: i64) -> laravel::Result<bool> {
    app.scope(async || {
        let user = User::query().find(id).await?;
        Ok::<_, laravel::Error>(user.is_some_and(|user| user.email_verified_at.is_some()))
    })
    .await
}

#[tokio::test]
async fn an_unverified_user_waits_at_the_gate_until_the_link_is_opened() -> laravel::Result<()> {
    let (app, vera, uma) = app().await?;
    app.get("/admin/").acting_as(&vera).await.assert_ok();

    let session = sign_in(&app, "uma@example.com").await;
    for page in ["/admin/", "/admin/profile"] {
        app.get(page)
            .with_cookies_from(&session)
            .await
            .assert_redirect_to("/admin/verify-email");
    }
    // A request of the page's script loads the gate whole.
    app.get("/admin/")
        .with_cookies_from(&session)
        .header("hx-request", "true")
        .await
        .assert_header("hx-redirect", "/admin/verify-email");

    let link = verification_link(&app, &session).await;
    assert!(link.starts_with(&format!("/admin/verify-email/{}/", uma.id)), "{link}");
    // A guest signs in first.
    app.get(&link).await.assert_redirect_to("/admin/login");
    assert!(!verified(&app, uma.id).await?);

    app.get(&link)
        .with_cookies_from(&session)
        .await
        .assert_redirect_to("/admin/");
    assert!(verified(&app, uma.id).await?);
    app.get("/admin/").with_cookies_from(&session).await.assert_ok();
    // A verified user has nothing to do at the gate.
    app.get("/admin/verify-email")
        .with_cookies_from(&session)
        .await
        .assert_redirect_to("/admin/");
    Ok(())
}

#[tokio::test]
async fn an_expired_or_changed_link_doesnt_verify() -> laravel::Result<()> {
    let (app, _, uma) = app().await?;
    let session = sign_in(&app, "uma@example.com").await;
    let link = verification_link(&app, &session).await;

    // Another hash in a link signed for this one, and a link without the panel's signature.
    let (path, query) = link.split_once('?').expect("the link is signed");
    let (base, _) = path.rsplit_once('/').expect("the link ends in the hash");
    let tampered = format!("{base}/{}?{query}", "0".repeat(40));
    let unsigned = format!("{path}?signature=nope");
    for broken in [tampered.as_str(), unsigned.as_str()] {
        app.get(broken)
            .with_cookies_from(&session)
            .await
            .assert_forbidden()
            .assert_see("This link doesn&#039;t work")
            .assert_see("action=\"/admin/verify-email\"");
    }
    assert!(!verified(&app, uma.id).await?);

    app.travel(61.minutes());
    app.get(&link)
        .with_cookies_from(&session)
        .await
        .assert_forbidden()
        .assert_see("This link doesn&#039;t work");
    assert!(!verified(&app, uma.id).await?);
    Ok(())
}

#[tokio::test]
async fn a_new_link_is_sent_on_request_but_not_too_often() -> laravel::Result<()> {
    let (app, _, _) = app().await?;
    let session = sign_in(&app, "uma@example.com").await;
    // The first visit sends one; the next ones don't.
    let mail = app.scope(async || mail::fake()).await;
    for _ in 0..2 {
        app.get("/admin/verify-email")
            .with_cookies_from(&session)
            .await
            .assert_ok();
    }
    mail.assert_queued_times::<VerifyEmail>(1);

    let resend = || {
        app.post("/admin/verify-email")
            .with_cookies_from(&session)
            .header("referer", "http://localhost/admin/verify-email")
    };
    for _ in 0..6 {
        let sent = resend().await;
        sent.assert_redirect_to("/admin/verify-email");
        app.get("/admin/verify-email")
            .with_cookies_from(&sent)
            .await
            .assert_see("A new link is on its way.");
    }
    mail.assert_queued_times::<VerifyEmail>(7);
    let waiting = resend().await;
    app.get("/admin/verify-email")
        .with_cookies_from(&waiting)
        .await
        .assert_see("Too many attempts. Try again in");
    mail.assert_queued_times::<VerifyEmail>(7);
    Ok(())
}

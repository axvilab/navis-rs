use laravel::auth::{Authenticatable, RememberToken};
use laravel::config::database::ConnectionConfig;
use laravel::db::AnyTransaction;
use laravel::hash::PasswordHash;
use laravel::model::{self, create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use navis::{Panel, PanelUser};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[default]
    pub is_admin: bool,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl PanelUser for User {
    fn name(&self) -> String {
        self.name.clone()
    }
    fn email(&self) -> String {
        self.email.clone()
    }
    fn can_access_panel(&self) -> bool {
        self.is_admin
    }
}

async fn users_table(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("name");
            table.string("email").unique();
            table.boolean("is_admin").default(false);
            table.string("password");
            table.remember_token();
            table.timestamps();
        })
        .await
}

/// A test application with the panel, an admin and a customer.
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
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(Panel::<User>::new().brand("Harbor Supplies").languages(["en", "uk"]));
        })
        .create();
    let users = app
        .scope(async || {
            laravel::db::transaction(async |tx| users_table(tx).await).await?;
            let admin = create!(User {
                name: "Demo Admin",
                email: "demo@example.com",
                is_admin: true,
                password: "demo-password",
            })
            .await?;
            let customer = create!(User {
                name: "Casey Customer",
                email: "customer@example.com",
                password: "demo-password",
            })
            .await?;
            Ok::<_, laravel::Error>((admin, customer))
        })
        .await?;
    Ok((app, users.0, users.1))
}

#[tokio::test]
async fn guests_are_sent_to_sign_in_and_back() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;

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
    let (app, _, _) = app().await?;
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
    let (app, _, customer) = app().await?;
    app.get("/admin").acting_as(&customer).await.assert_forbidden();
    Ok(())
}

#[tokio::test]
async fn the_dashboard_shows_the_shell() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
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
    let (app, admin, _) = app().await?;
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
async fn signing_out_and_assets() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    app.post("/admin/logout")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/login")
        .assert_guest();
    app.get("/vendor/navis/css/navis.css").await.assert_ok();
    app.get("/vendor/navis/js/navis.js").await.assert_ok();
    Ok(())
}

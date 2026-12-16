#![allow(dead_code, unused_imports, unused_macros)]
pub use laravel::auth::{Authenticatable, RememberToken, UserProvider};
use laravel::config::database::ConnectionConfig;
use laravel::foundation::ServiceProvider;
pub use laravel::hash::PasswordHash;
use laravel::model::{HasMany, create, model};
use laravel::testing::prelude::*;
use navis::PanelUser;
use navis_activity::Activity;

macro_rules! user {
    ($name:ident, $named:ident) => {
        #[model]
        #[derive(Authenticatable)]
        pub struct $name {
            pub id: i64,
            pub $named: String,
            pub email: String,
            #[serde(skip)]
            pub password: PasswordHash,
            #[serde(skip)]
            pub remember_token: Option<RememberToken>,
        }

        impl PanelUser for $name {
            fn name(&self) -> String {
                self.$named.clone()
            }
            fn email(&self) -> String {
                self.email.clone()
            }
            fn can_access_panel(&self) -> bool {
                true
            }
        }
    };
}

pub(crate) use user;

/// The application's own model and resource, in both applications.
#[model]
pub struct Order {
    pub id: i64,
    pub reference: String,
    #[has_many(foreign_key = "subject_id", filter = Activity::subject_type.eq("order"))]
    pub activities: HasMany<Activity>,
}

pub async fn application<P: UserProvider>(
    table: &'static str,
    named: &'static str,
    provider: impl ServiceProvider,
) -> laravel::Result<Application> {
    let mut connection = ConnectionConfig::new("sqlite::memory:");
    connection.max_connections = 1;
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .with_auth(|auth, _| {
            auth.session::<P>();
        })
        .with_providers(|providers| {
            providers.add(provider);
        })
        .create();
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create(table, |table| {
                    table.id();
                    table.string(named);
                    table.string("email");
                    table.string("password");
                    table.remember_token();
                })
                .await?;
            tx.schema()
                .create("orders", |table| {
                    table.id();
                    table.string("reference");
                })
                .await
        })
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    // The plugin brings its table, so a panel without it has none.
    app.command("migrate").await.assert_successful();
    app.scope(async || {
        create!(Order { reference: "A-1" }).await?;
        if !laravel::db::default_connection()?
            .schema()
            .has_table("activities")
            .await?
        {
            return Ok(());
        }
        for (what, by, subject) in [
            ("Shipped", "Olena", Some(1)),
            ("Paid", "Petro", Some(2)),
            ("secret of olena@example.com", "Petro", None),
        ] {
            create!(Activity {
                what: what,
                by: by,
                subject_type: subject.map(|_| "order".to_owned()),
                subject_id: subject,
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    Ok(app)
}

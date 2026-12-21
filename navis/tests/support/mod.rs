//! What the tests share: the models, their tables, and an application with the panel.
#![allow(dead_code)]

use laravel::auth::{Authenticatable, RememberToken};
use laravel::config::database::ConnectionConfig;
use laravel::db::{Json, Transaction};
use laravel::hash::PasswordHash;
use laravel::model::{self, create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use navis::{Language, Panel, PanelUser};

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[default]
    pub is_admin: bool,
    /// May see the orders but not change them.
    #[default]
    pub is_clerk: bool,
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
        self.is_admin || self.is_clerk
    }
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
    #[default]
    pub in_stock: bool,
    pub released_on: Option<Date>,
    pub notes: Option<String>,
    pub photo: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[model]
pub struct Order {
    pub id: i64,
    pub reference: String,
    #[default]
    pub is_paid: bool,
    pub ships_at: Option<Timestamp>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// Clerks see the orders; only admins change them, and nobody deletes a paid one.
pub struct OrderPolicy;

#[laravel::auth::policy]
impl OrderPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin || user.is_clerk
    }
    pub fn create(user: &User) -> bool {
        user.is_admin
    }
    pub fn view(user: &User, _order: &Order) -> bool {
        user.is_admin
    }
    pub fn update(user: &User, _order: &Order) -> bool {
        user.is_admin
    }
    pub fn delete(user: &User, order: &Order) -> bool {
        user.is_admin && !order.is_paid
    }
}

/// Only admins see the audit log.
#[model]
pub struct AuditEntry {
    pub id: i64,
    pub what: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

pub struct AuditEntryPolicy;

#[laravel::auth::policy]
impl AuditEntryPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin
    }
    pub fn create(_user: &User) -> bool {
        false
    }
    pub fn view(_user: &User, _entry: &AuditEntry) -> bool {
        true
    }
    pub fn update(_user: &User, _entry: &AuditEntry) -> bool {
        false
    }
    pub fn delete(_user: &User, _entry: &AuditEntry) -> bool {
        false
    }
}

pub async fn tables(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("name");
            table.string("email").unique();
            table.boolean("is_admin").default(false);
            table.boolean("is_clerk").default(false);
            table.string("password");
            table.remember_token();
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("orders", |table| {
            table.id();
            table.string("reference");
            table.boolean("is_paid").default(false);
            table.timestamp("ships_at").nullable();
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("audit_entries", |table| {
            table.id();
            table.string("what");
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("products", |table| {
            table.id();
            table.string("name");
            table.string("sku").unique();
            table.big_integer("price_cents");
            table.string("status");
            table.boolean("in_stock").default(false);
            table.date("released_on").nullable();
            table.text("notes").nullable();
            table.string("photo").nullable();
            table.timestamps();
        })
        .await?;
    tx.schema()
        .create("bundles", |table| {
            table.id();
            table.string("name");
            table.json("tags");
            table.json("finishes");
            table.json("parts");
            table.json("specs");
            table.json("photos").nullable();
            table.timestamps();
        })
        .await
}

/// A finish a bundle comes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, laravel::Enum)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    Brass,
    Steel,
    Bronze,
}

/// One line of a bundle: what is in it and how many.
#[laravel::input]
#[derive(Clone, Debug, PartialEq, serde::Serialize, laravel::db::Json)]
pub struct Part {
    #[validate(required, max_length(40))]
    pub name: String,
    #[validate(min_value(1))]
    pub quantity: i64,
}

/// Products sold together: lists of words, of choices and of parts, and named details.
#[model]
pub struct Bundle {
    pub id: i64,
    pub name: String,
    pub tags: Json<Vec<String>>,
    pub finishes: Json<Vec<Finish>>,
    pub parts: Json<Vec<Part>>,
    pub specs: Json<std::collections::BTreeMap<String, String>>,
    pub photos: Option<Json<Vec<String>>>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// A connection to SQLite in memory.
pub fn sqlite() -> ConnectionConfig {
    let mut connection = ConnectionConfig::new("sqlite::memory:");
    connection.max_connections = 1;
    connection
}

/// One test per scenario and database: SQLite in memory, and a fresh database named `$database`
/// on the PostgreSQL and MySQL servers that `NAVIS_TEST_POSTGRES_URL` and `NAVIS_TEST_MYSQL_URL`
/// name. A scenario takes the connection to its database.
#[allow(unused_macros)]
macro_rules! on_each_database {
    ($($scenario:ident => $database:literal,)*) => {
        mod sqlite {
            $(
                #[tokio::test]
                async fn $scenario() -> laravel::Result<()> {
                    super::$scenario(crate::support::sqlite()).await
                }
            )*
        }

        #[cfg(feature = "postgres")]
        mod postgres {
            $(
                #[tokio::test]
                async fn $scenario() -> laravel::Result<()> {
                    let url = std::env::var("NAVIS_TEST_POSTGRES_URL")?;
                    super::$scenario(crate::support::fresh_database(&url, $database).await?).await
                }
            )*
        }

        #[cfg(feature = "mysql")]
        mod mysql {
            $(
                #[tokio::test]
                async fn $scenario() -> laravel::Result<()> {
                    let url = std::env::var("NAVIS_TEST_MYSQL_URL")?;
                    super::$scenario(crate::support::fresh_database(&url, $database).await?).await
                }
            )*
        }
    };
}

#[allow(unused_imports)]
pub(crate) use on_each_database;

/// A connection to a new, empty database named `name` on the server that `url` points at, so each
/// test has a database of its own.
#[cfg(any(feature = "postgres", feature = "mysql"))]
pub async fn fresh_database(url: &str, name: &str) -> laravel::Result<ConnectionConfig> {
    use laravel::config::database::Database;
    use laravel::db::AssertSqlSafe;
    use laravel::db::DatabaseManager;

    let (server, _) = url.rsplit_once('/').expect("the URL names a database");
    let force = if url.starts_with("postgres") {
        " WITH (FORCE)"
    } else {
        ""
    };
    let connection = DatabaseManager::new(&Database::default(), "/tmp").connect(ConnectionConfig::new(url))?;
    for sql in [
        format!("DROP DATABASE IF EXISTS {name}{force}"),
        format!("CREATE DATABASE {name}"),
    ] {
        connection.query(AssertSqlSafe(sql)).statement().await?;
    }
    connection.close().await;
    Ok(ConnectionConfig::new(format!("{server}/{name}")))
}

/// The test application's own Ukrainian names.
const UKRAINIAN: &str = r#"{
    "Product": "Товар",
    "Products": "Товари",
    "Name": "Назва",
    "Active": "Активний",
    "Shop": "Магазин"
}"#;

/// The views of every test application: with `NAVIS_TEST_STRICT_TEMPLATES` set, templates run
/// under MiniJinja's `Strict` undefined behaviour, as an application may choose, so a template
/// that reads a value the panel doesn't send fails instead of drawing nothing.
pub fn views(views: &mut laravel::view::ViewConfig, _: &laravel::config::Config) {
    if std::env::var_os("NAVIS_TEST_STRICT_TEMPLATES").is_some() {
        views.minijinja(|environment| {
            environment.set_undefined_behavior(laravel::view::minijinja::UndefinedBehavior::Strict);
        });
    }
}

/// A test application on `connection` with the panel, an admin and a customer.
pub async fn app(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    app_with(connection, |panel| panel).await
}

/// [`app`], with the panel changed by `change`.
pub async fn app_with(
    connection: ConnectionConfig,
    change: impl FnOnce(Panel<User>) -> Panel<User> + Send + 'static,
) -> laravel::Result<(Application, User, User)> {
    app_routed(connection, change, |_| {}).await
}

/// [`app_with`], with the application's own web pages added by `routes`.
pub async fn app_routed(
    connection: ConnectionConfig,
    change: impl FnOnce(Panel<User>) -> Panel<User> + Send + 'static,
    routes: impl FnOnce(&mut Router) + 'static,
) -> laravel::Result<(Application, User, User)> {
    app_configured(connection, change, routes, |_| {}).await
}

/// [`app_routed`], with the application's configuration changed by `configure` as well.
pub async fn app_configured(
    connection: ConnectionConfig,
    change: impl FnOnce(Panel<User>) -> Panel<User> + Send + 'static,
    routes: impl FnOnce(&mut Router) + 'static,
    configure: impl FnOnce(&mut laravel::config::Config) + 'static,
) -> laravel::Result<(Application, User, User)> {
    app_built(connection, change, routes, configure, |_| {}).await
}

/// [`app_routed`], with services of the application's own bound by `services`.
pub async fn app_serving(
    connection: ConnectionConfig,
    routes: impl FnOnce(&mut Router) + 'static,
    services: impl FnOnce(&mut laravel::container::Registrar) + 'static,
) -> laravel::Result<(Application, User, User)> {
    app_built(connection, |panel| panel, routes, |_| {}, services).await
}

/// [`app_configured`], with services of the application's own bound by `services`.
pub async fn app_built(
    connection: ConnectionConfig,
    change: impl FnOnce(Panel<User>) -> Panel<User> + Send + 'static,
    routes: impl FnOnce(&mut Router) + 'static,
    configure: impl FnOnce(&mut laravel::config::Config) + 'static,
    services: impl FnOnce(&mut laravel::container::Registrar) + 'static,
) -> laravel::Result<(Application, User, User)> {
    app_extended(connection, change, routes, configure, services, |builder| builder).await
}

/// [`app_built`], with the application's builder changed by `extend` as well, such as to add a
/// package's service provider.
pub async fn app_extended(
    connection: ConnectionConfig,
    change: impl FnOnce(Panel<User>) -> Panel<User> + Send + 'static,
    routes: impl FnOnce(&mut Router) + 'static,
    configure: impl FnOnce(&mut laravel::config::Config) + 'static,
    services: impl FnOnce(&mut laravel::container::Registrar) + 'static,
    extend: impl FnOnce(laravel::foundation::ApplicationBuilder) -> laravel::foundation::ApplicationBuilder,
) -> laravel::Result<(Application, User, User)> {
    let app = extend(Application::configure().for_testing(env!("CARGO_MANIFEST_DIR")))
        .with_views(views)
        .with_services(services)
        .with_routing(|routing, _| {
            routing.web(routes);
        })
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
            configure(config);
        })
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(change(
                Panel::<User>::new()
                    .brand("Harbor Supplies")
                    .languages([
                        Language::En,
                        Language::Uk,
                        Language::De,
                        Language::Es,
                        Language::Fr,
                        Language::It,
                        Language::Ja,
                        Language::Nl,
                        Language::Pl,
                        Language::PtBr,
                        Language::Tr,
                        Language::ZhCn,
                    ])
                    .translations(Language::Uk, UKRAINIAN)
                    .timezone(TimeZone::get("Europe/Kyiv").unwrap()),
            ));
        })
        .create();
    let users = app
        .scope(async || {
            laravel::db::transaction(async |tx| tables(tx).await).await?;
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

/// Adds `count` products: "Product 01" … with rising prices, every third one a draft.
pub async fn products(app: &Application, count: i64) -> laravel::Result<()> {
    app.scope(async || {
        for number in 1..=count {
            create!(Product {
                name: format!("Product {number:02}"),
                sku: format!("SKU-{number:03}"),
                price_cents: number * 1000 + 99,
                status: if number % 3 == 0 { "draft" } else { "active" },
                in_stock: number % 2 == 0,
                released_on: (number % 4 != 0).then(|| laravel::time::civil::date(2026, 1, 5)),
            })
            .await?;
        }
        Ok(())
    })
    .await
}

/// The queries an application runs, kept while a request is being counted. Each test has an
/// application of its own, and a listener belongs to its application's database manager, so
/// tests running side by side never count each other's queries.
#[derive(Clone, Default)]
pub struct QueryLog(std::sync::Arc<std::sync::Mutex<Option<Vec<String>>>>);

impl QueryLog {
    /// Listens to the queries of `app`.
    pub async fn listen(app: &Application) -> Self {
        let log = Self::default();
        let kept = log.0.clone();
        app.scope(async move || {
            laravel::db::listen(move |query| {
                if let Some(queries) = kept.lock().unwrap().as_mut() {
                    queries.push(query.sql.clone());
                }
            });
        })
        .await;
        log
    }

    /// What `work` answers, with the SQL of every query it ran, in order.
    pub async fn count<T>(&self, work: impl std::future::IntoFuture<Output = T>) -> (T, Vec<String>) {
        *self.0.lock().unwrap() = Some(Vec::new());
        let answer = work.await;
        let queries = self.0.lock().unwrap().take().unwrap_or_default();
        (answer, queries)
    }
}

/// Checks that a page ran as many queries with many rows as with few, so it reads no row by
/// row, and no more than `budget`; on failure it prints the queries of both.
pub fn assert_queries(page: &str, few: &[String], many: &[String], budget: usize) {
    let listed = |queries: &[String]| {
        queries
            .iter()
            .enumerate()
            .map(|(at, sql)| format!("  {}. {sql}", at + 1))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert!(
        few.len() == many.len() && many.len() <= budget,
        "{page}: {} queries with few rows, {} with many, at most {budget} expected\nwith few rows:\n{}\nwith many rows:\n{}",
        few.len(),
        many.len(),
        listed(few),
        listed(many),
    );
}

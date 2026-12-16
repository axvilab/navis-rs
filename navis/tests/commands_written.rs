//! What the commands write, in an application: it compiles as it was written, the panel starts
//! with it, and its forms save. `tests/commands.rs` holds the commands to the same files.
mod support;
mod written;

use laravel::config::database::ConnectionConfig;
use laravel::db::Driver;
use laravel::hash;
use laravel::testing::prelude::*;
use serde_json::json;
use support::{app, app_with, on_each_database, sqlite};

/// The application's models, where the written files look for them. Each database's has the types
/// its columns are read as.
mod models {
    use laravel::model::model;
    use laravel::numeric::Decimal;
    use laravel::str::Uuid;
    use laravel::time::Timestamp;
    use laravel::time::civil::{Date, Time};

    pub use crate::support::User;

    #[model(table = "samples")]
    pub struct SqliteSample {
        pub id: i64,
        pub name: String,
        pub slug: String,
        pub country: String,
        pub r#type: Option<String>,
        pub code: Option<String>,
        pub body: String,
        pub notes: Option<String>,
        pub count: i64,
        pub views: Option<i64>,
        pub rank: i64,
        pub stock: i64,
        pub ratio: f64,
        pub weight: Option<f64>,
        pub price: Decimal,
        pub old_price: Option<Decimal>,
        pub is_open: bool,
        pub is_checked: Option<bool>,
        pub status: String,
        pub labels: Option<String>,
        pub born_on: Option<Date>,
        pub opens_at: Option<Time>,
        pub seen_at: Timestamp,
        pub meets_at: Option<Timestamp>,
        pub year: i64,
        pub author_id: i64,
        pub created_at: Option<Timestamp>,
        pub updated_at: Option<Timestamp>,
    }

    /// PostgreSQL's and MySQL's, whose columns say more of what they hold.
    macro_rules! sample {
        ($name:ident) => {
            #[model(table = "samples")]
            pub struct $name {
                pub id: i64,
                pub name: String,
                pub slug: String,
                pub country: String,
                pub r#type: Option<String>,
                pub code: Option<Uuid>,
                pub body: String,
                pub notes: Option<String>,
                pub count: i32,
                pub views: Option<i64>,
                pub rank: i16,
                pub stock: i32,
                pub ratio: f64,
                pub weight: Option<f64>,
                pub price: Decimal,
                pub old_price: Option<Decimal>,
                pub is_open: bool,
                pub is_checked: Option<bool>,
                pub status: String,
                pub born_on: Option<Date>,
                pub opens_at: Option<Time>,
                pub seen_at: Timestamp,
                pub meets_at: Option<Timestamp>,
                pub year: i32,
                pub author_id: i64,
                pub created_at: Option<Timestamp>,
                pub updated_at: Option<Timestamp>,
            }
        };
    }
    sample!(PostgresSample);
    sample!(MysqlSample);
}

#[path = "written/activity_log.rs"]
pub mod activity_log;
#[path = "written/dashboard.rs"]
pub mod dashboard;
#[path = "written/mysql_samples.rs"]
pub mod mysql_samples;
#[path = "written/postgres_samples.rs"]
pub mod postgres_samples;
#[path = "written/sales_report.rs"]
pub mod sales_report;
#[path = "written/sqlite_samples.rs"]
pub mod sqlite_samples;
#[path = "written/users.rs"]
pub mod users;

on_each_database! {
    a_written_resource_lists_creates_and_changes => "navis_commands_written",
}

async fn a_written_resource_lists_creates_and_changes(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let driver = app
        .scope(async || {
            laravel::db::transaction(async |tx| written::samples(tx).await).await?;
            Ok::<_, laravel::Error>(laravel::db::default_connection()?.driver())
        })
        .await?;
    let address = match driver {
        Driver::Sqlite => "/admin/sqlite-samples",
        Driver::Postgres => "/admin/postgres-samples",
        _ => "/admin/mysql-samples",
    };

    app.get(format!("{address}/create"))
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("name=\"type\"");
    let author = admin.id.to_string();
    let sent = |slug: &'static str, stock: &'static str| {
        [
            ("name", "Rope"),
            ("slug", slug),
            ("country", "UA"),
            ("type", "line"),
            ("code", "0b0f3a4e-8a39-4b5c-9d0f-0a1b2c3d4e5f"),
            ("body", "Holds."),
            ("notes", ""),
            ("count", "3"),
            ("views", ""),
            ("rank", "1"),
            ("stock", stock),
            ("ratio", "0.5"),
            ("weight", "1.25"),
            ("price", "12.50"),
            ("old_price", ""),
            ("is_open", "1"),
            ("is_checked", "0"),
            ("status", "draft"),
            ("born_on", "2026-01-05"),
            ("opens_at", "09:30"),
            ("seen_at", "2026-01-05T10:30"),
            ("meets_at", ""),
            ("year", "2026"),
            ("author_id", author.as_str()),
        ]
    };
    app.post(address)
        .acting_as(&admin)
        .form(sent("rope", "4"))
        .await
        .assert_redirect_to(address);
    app.assert_database_has(
        "samples",
        json!({ "slug": "rope", "type": "line", "count": 3, "year": 2026 }),
    )
    .await;

    // The table's rules: one slug for one record, its own again when it is changed.
    app.post(address)
        .acting_as(&admin)
        .from(&format!("{address}/create"))
        .form(sent("rope", "4"))
        .await
        .assert_redirect_back_with_errors(&["slug"]);
    app.post(format!("{address}/1"))
        .acting_as(&admin)
        .form(sent("rope", "5"))
        .await
        .assert_redirect_to(address);
    app.assert_database_has("samples", json!({ "id": 1, "stock": 5 })).await;
    app.get(address).acting_as(&admin).await.assert_ok().assert_see("Rope");
    Ok(())
}

#[tokio::test]
async fn a_written_user_keeps_the_password_left_empty() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.scope(async || laravel::db::transaction(async |tx| written::samples(tx).await).await)
        .await?;

    let sent = |name: &'static str, password: &'static str| {
        [
            ("name", name),
            ("email", "nova@example.com"),
            ("is_admin", "0"),
            ("is_clerk", "0"),
            ("password", password),
        ]
    };
    let refused = app
        .post("/admin/users")
        .acting_as(&admin)
        .from("/admin/users/create")
        .form(sent("Nova", ""))
        .await;
    refused.assert_redirect_back_with_errors(&["password"]);
    app.post("/admin/users")
        .acting_as(&admin)
        .form(sent("Nova", "a-long-password"))
        .await
        .assert_redirect_to("/admin/users");

    app.post("/admin/users/3")
        .acting_as(&admin)
        .form(sent("Nova N.", ""))
        .await
        .assert_redirect_to("/admin/users");
    let nova = app.scope(async || models::User::find_or_fail(3).await).await?;
    assert_eq!(nova.name, "Nova N.");
    assert!(hash::check("a-long-password", &nova.password).await);
    Ok(())
}

#[tokio::test]
async fn the_written_pages_open() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.scope(async || laravel::db::transaction(async |tx| written::samples(tx).await).await)
        .await?;
    app.get("/admin/sales-report")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["Sales report", "Nothing here yet."]);
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/users\"");
    Ok(())
}

#[tokio::test]
async fn the_written_plugin_adds_its_page() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.plugin(activity_log::ActivityLog)).await?;
    app.scope(async || laravel::db::transaction(async |tx| written::samples(tx).await).await)
        .await?;
    app.get("/admin/activity-log")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["Activity log", "Nothing here yet."]);
    app.command("navis:plugin Users")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("The panel already has a resource at `/admin/users`");
    Ok(())
}

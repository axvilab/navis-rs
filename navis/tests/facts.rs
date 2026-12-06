//! A generated table shows only what the model shows, and nothing before a row has said what that
//! is; a column that holds a secret never shows by itself.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use navis::Resource;
use support::{AuditEntry, app, on_each_database};

pub struct AuditEntries;

#[navis::resource]
impl Resource for AuditEntries {
    type Model = AuditEntry;
}

/// An account whose model shows its secrets in JSON, as a careless model may.
#[model]
pub struct ApiAccount {
    pub id: i64,
    pub email: String,
    pub password_hash: String,
    pub api_token: String,
    pub client_secret: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

pub struct ApiAccounts;

#[navis::resource]
impl Resource for ApiAccounts {
    type Model = ApiAccount;
}

async fn an_empty_generated_table_shows_nothing_it_might_hide(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let page = app.get("/admin/audit-entries").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("No audit entries yet")
        .assert_dont_see("data-col=\"what\"")
        .assert_dont_see("id=\"nv-search\"");
    // A search sent by hand finds nothing and fails nothing.
    app.get("/admin/audit-entries?search=x&sort=what")
        .acting_as(&admin)
        .await
        .assert_ok();

    // Once a row says what the model shows, the table shows it.
    app.scope(async || create!(AuditEntry { what: "Signed in" }).await)
        .await?;
    app.get("/admin/audit-entries")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Signed in")
        .assert_see("data-col=\"what\"")
        .assert_see("id=\"nv-search\"");
    Ok(())
}

async fn a_secret_column_never_shows_by_itself(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("api_accounts", |table| {
                    table.id();
                    table.string("email");
                    table.string("password_hash");
                    table.string("api_token");
                    table.string("client_secret");
                    table.timestamps();
                })
                .await
        })
        .await?;
        create!(ApiAccount {
            email: "bot@example.com",
            password_hash: "$argon2id$hash",
            api_token: "tok-123",
            client_secret: "shh-456",
        })
        .await
    })
    .await?;
    let page = app.get("/admin/api-accounts").acting_as(&admin).await;
    page.assert_ok().assert_see("bot@example.com");
    for secret in [
        "$argon2id$hash",
        "tok-123",
        "shh-456",
        "Password hash",
        "Api token",
        "Client secret",
    ] {
        page.assert_dont_see(secret);
    }
    // Nor is it searched: finding a row by its token would tell the token.
    let searched = app.get("/admin/api-accounts?search=tok-123").acting_as(&admin).await;
    searched.assert_ok().assert_dont_see("bot@example.com");
    let csv = app.get("/admin/api-accounts/export").acting_as(&admin).await;
    csv.assert_not_found();
    Ok(())
}

on_each_database! {
    an_empty_generated_table_shows_nothing_it_might_hide => "navis_facts_1",
    a_secret_column_never_shows_by_itself => "navis_facts_2",
}

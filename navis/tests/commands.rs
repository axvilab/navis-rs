//! The panel's console commands: what they write, what they ask and what they refuse.
mod support;
mod written;

use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};

use laravel::config::database::ConnectionConfig;
use laravel::db::Driver;
use laravel::hash;
use laravel::model::create;
use laravel::testing::prelude::*;
use laravel::validation::PasswordRule;
use navis::{NewUser, Panel};
use support::{User, app_built, app_configured, app_with, on_each_database, sqlite};

/// The folder of an application, deleted with the test that made it.
struct Folder(PathBuf);

impl Folder {
    /// A folder with these files, all empty.
    fn with(files: &[&str]) -> Self {
        let name = format!("navis-commands-{}", laravel::str::random(12));
        let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        fs::create_dir_all(base.join("src")).unwrap();
        for file in files {
            let file = base.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        Self(base)
    }
}

impl Deref for Folder {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A test application whose code is in `base`.
async fn app_in(connection: ConnectionConfig, base: &Path) -> laravel::Result<Application> {
    let base = base.to_owned();
    let (app, ..) = app_configured(
        connection,
        |panel| panel,
        |_| {},
        move |config| config.app.base_path = base,
    )
    .await?;
    Ok(app)
}

on_each_database! {
    a_resource_takes_its_fields_from_the_table => "navis_commands",
}

async fn a_resource_takes_its_fields_from_the_table(connection: ConnectionConfig) -> laravel::Result<()> {
    let base = Folder::with(&["src/lib.rs", "src/admin/mod.rs"]);
    let app = app_in(connection, &base).await?;
    let driver = app
        .scope(async || {
            laravel::db::transaction(async |tx| written::samples(tx).await).await?;
            Ok::<_, laravel::Error>(laravel::db::default_connection()?.driver())
        })
        .await?;
    let (database, expected) = match driver {
        Driver::Sqlite => ("sqlite", include_str!("written/sqlite_samples.rs")),
        Driver::Postgres => ("postgres", include_str!("written/postgres_samples.rs")),
        _ => ("mysql", include_str!("written/mysql_samples.rs")),
    };

    let result = app
        .command(&format!("navis:resource '{database} sample' --table samples"))
        .await;
    result.assert_successful();
    let file = format!("src/admin/{database}_samples.rs");
    result
        .assert_error_output_contains(&file)
        .assert_error_output_contains("Left for you to write: ")
        .assert_error_output_contains(&format!("Add to `src/admin/mod.rs`:\npub mod {database}_samples;"));
    assert_eq!(fs::read_to_string(base.join(file))?, expected);
    Ok(())
}

#[tokio::test]
async fn a_user_resource_keeps_its_password_apart() -> laravel::Result<()> {
    let base = Folder::with(&["src/lib.rs", "src/admin.rs"]);
    let app = app_in(sqlite(), &base).await?;

    app.command("navis:resource")
        .expects_question("Which model is the resource for?", "users")
        .await
        .assert_successful()
        .assert_error_output_contains("Resource `Users` of the model `User` created at `src/admin/users.rs`.")
        .assert_error_output_contains("Add to `src/admin.rs`:\npub mod users;");
    assert_eq!(
        fs::read_to_string(base.join("src/admin/users.rs"))?,
        include_str!("written/users.rs")
    );
    Ok(())
}

#[tokio::test]
async fn without_a_table_the_resource_has_no_form_and_says_so() -> laravel::Result<()> {
    let base = Folder::with(&["src/main.rs"]);
    let app = app_in(sqlite(), &base).await?;

    app.command("navis:resource OrderLine")
        .await
        .assert_successful()
        .assert_error_output_contains("There is no table `order_lines` yet, so the resource has no form.")
        .assert_error_output_contains("Add to `src/admin/mod.rs`:\npub mod order_lines;")
        .assert_error_output_contains("Add to `src/main.rs`:\npub mod admin;");
    let file = fs::read_to_string(base.join("src/admin/order_lines.rs"))?;
    assert!(
        file.contains("#[navis::resource]\nimpl Resource for OrderLines"),
        "{file}"
    );

    // A table that was named is meant to be there.
    app.command("navis:resource Invoice --table invoces")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("There is no table `invoces`.");
    assert!(!base.join("src/admin/invoices.rs").exists());
    Ok(())
}

#[tokio::test]
async fn nothing_is_written_over_or_outside_the_code() -> laravel::Result<()> {
    let base = Folder::with(&["src/lib.rs", "src/admin/users.rs"]);
    let app = app_in(sqlite(), &base).await?;

    for (command, why) in [
        ("navis:resource User", "`src/admin/users.rs` already exists"),
        ("navis:resource User --path app", "`--path app` isn't under `src`"),
        ("navis:resource 'blog::Post'", "`blog::Post` can't be a name"),
        ("navis:page users", "`src/admin/users.rs` already exists"),
        ("navis:page Move", "`move` is a word of Rust"),
        (
            "navis:page Profile",
            "`/admin/profile` is a page of the panel's own; give this one another name.",
        ),
    ] {
        app.command(command)
            .await
            .assert_exit_code(1)
            .assert_error_output_contains(why);
    }
    assert_eq!(fs::read_to_string(base.join("src/admin/users.rs"))?, "");
    assert_eq!(fs::read_dir(base.join("src/admin"))?.count(), 1);

    let elsewhere = app_in(sqlite(), &base.join("src")).await?;
    elsewhere
        .command("navis:page Reports")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("There is no `src` folder here");
    Ok(())
}

#[tokio::test]
async fn a_page_is_asked_for_and_written() -> laravel::Result<()> {
    let base = Folder::with(&["src/lib.rs", "src/admin/mod.rs"]);
    let app = app_in(sqlite(), &base).await?;

    app.command("navis:page")
        .expects_question("What is the page called?", "Sales report")
        .await
        .assert_successful()
        .assert_error_output_contains("Add to `src/admin/mod.rs`:\npub mod sales_report;");
    // Nobody to ask: a dashboard has a name to fall back on, another page doesn't.
    app.command("navis:page --dashboard --no-interaction")
        .await
        .assert_successful();
    app.command("navis:page --no-interaction").await.assert_exit_code(1);

    for (file, expected) in [
        ("sales_report.rs", include_str!("written/sales_report.rs")),
        ("dashboard.rs", include_str!("written/dashboard.rs")),
    ] {
        assert_eq!(fs::read_to_string(base.join("src/admin").join(file))?, expected);
    }
    Ok(())
}

#[tokio::test]
async fn a_plugin_is_a_crate_of_its_own() -> laravel::Result<()> {
    let base = Folder::with(&["src/lib.rs"]);
    let app = app_in(sqlite(), &base).await?;

    app.command("navis:plugin")
        .expects_question("What is the plugin called?", "Activity log")
        .await
        .assert_successful()
        .assert_error_output_contains("navis-activity-log = { path = \"packages/navis-activity-log\" }")
        .assert_error_output_contains(".plugin(navis_activity_log::ActivityLog)");
    let written = base.join("packages/navis-activity-log");
    assert_eq!(
        fs::read_to_string(written.join("src/lib.rs"))?,
        include_str!("written/activity_log.rs")
    );
    assert!(fs::read_to_string(written.join("Cargo.toml"))?.starts_with("[package]\nname = \"navis-activity-log\"\n"));

    for (command, why) in [
        (
            "navis:plugin navis-activity-log",
            "`packages/navis-activity-log` already exists",
        ),
        (
            "navis:plugin Notes --path ../other",
            "`--path ../other` isn't in the application's folder",
        ),
        ("navis:plugin Page", "`Page` already means something"),
        ("navis:plugin Profile", "`/admin/profile` is a page of the panel's own"),
    ] {
        app.command(command)
            .await
            .assert_exit_code(1)
            .assert_error_output_contains(why);
    }
    assert_eq!(fs::read_dir(base.join("packages"))?.count(), 1);

    app.command("navis:plugin Notes --path crates")
        .await
        .assert_successful();
    assert!(base.join("crates/navis-notes/src/lib.rs").exists());
    Ok(())
}

/// The panel of these tests, whose users are admins unless their name says otherwise.
fn making_users(panel: Panel<User>) -> Panel<User> {
    panel.make_user(async |new: NewUser| {
        create!(User {
            is_admin: new.name != "Casey",
            name: new.name,
            email: new.email,
            password: new.password,
        })
        .await
    })
}

#[tokio::test]
async fn a_user_is_made_from_answers() -> laravel::Result<()> {
    let (app, ..) = app_with(sqlite(), making_users).await?;

    // Every wrong answer is asked for again.
    let result = app
        .command("navis:user")
        .expects_question("What is the user's name?", " Nova Newcomer ")
        .expects_question("What is their email address?", "nova")
        .expects_question("What is their email address?", "Demo@example.com")
        .expects_question("What is their email address?", "Nova@Example.com")
        .expects_password("Choose a password", "short")
        .expects_password("Choose a password", "a-long-password")
        .expects_password("The same password again", "another-password")
        .expects_password("Choose a password", "a-long-password")
        .expects_password("The same password again", "a-long-password")
        .await;
    result
        .assert_successful()
        .assert_error_output_contains("must be a valid email address")
        .assert_error_output_contains("`demo@example.com` already has a user.")
        .assert_error_output_contains("at least 8 characters")
        .assert_error_output_contains("The two passwords differ.")
        .assert_error_output_contains("User `nova@example.com` created.")
        .assert_error_output_contains("/admin/login")
        .assert_error_output_missing("a-long-password")
        .assert_error_output_missing("another-password");

    let user = app
        .scope(async || User::query().filter(User::email.eq("nova@example.com")).sole().await)
        .await?;
    assert_eq!(user.name, "Nova Newcomer");
    assert!(user.is_admin);
    assert!(hash::check("a-long-password", &user.password).await);
    Ok(())
}

#[tokio::test]
async fn a_user_who_may_not_enter_is_said_so() -> laravel::Result<()> {
    let (app, ..) = app_with(sqlite(), making_users).await?;
    app.command("navis:user")
        .expects_question("What is the user's name?", "Casey")
        .expects_question("What is their email address?", "casey@example.com")
        .expects_password("Choose a password", "a-long-password")
        .expects_password("The same password again", "a-long-password")
        .await
        .assert_successful()
        .assert_error_output_contains("They may not enter the panel: `can_access_panel` says no.")
        .assert_error_output_missing("/admin/login");
    Ok(())
}

/// The address may be taken by another row between the question and the insert.
#[tokio::test]
async fn a_user_the_database_refuses_shows_no_password() -> laravel::Result<()> {
    let refused = |panel: Panel<User>| {
        panel.make_user(async |new: NewUser| {
            create!(User {
                name: new.name,
                email: "demo@example.com",
                password: new.password,
            })
            .await
        })
    };
    let (app, ..) = app_with(sqlite(), refused).await?;
    app.command("navis:user")
        .expects_question("What is the user's name?", "Nova")
        .expects_question("What is their email address?", "nova@example.com")
        .expects_password("Choose a password", "a-long-password")
        .expects_password("The same password again", "a-long-password")
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("users.email")
        .assert_error_output_missing("a-long-password")
        .assert_error_output_missing("$2");
    Ok(())
}

#[tokio::test]
async fn the_password_keeps_to_the_applications_rule() -> laravel::Result<()> {
    let (app, ..) = app_built(
        sqlite(),
        making_users,
        |_| {},
        |_| {},
        |app| {
            app.instance(PasswordRule::min(4).numbers());
        },
    )
    .await?;
    app.command("navis:user")
        .expects_question("What is the user's name?", "Nova")
        .expects_question("What is their email address?", "nova@example.com")
        .expects_password("Choose a password", "a-long-password")
        .expects_password("Choose a password", "abc1")
        .expects_password("The same password again", "abc1")
        .await
        .assert_successful()
        .assert_error_output_contains("at least one number");
    Ok(())
}

#[tokio::test]
async fn without_a_terminal_no_user_is_made() -> laravel::Result<()> {
    let (app, ..) = app_with(sqlite(), making_users).await?;
    for command in ["navis:user", "navis:user --no-interaction"] {
        app.command(command)
            .await
            .assert_exit_code(1)
            .assert_error_output_contains("it needs a terminal")
            .assert_error_output_contains("make the user in a seeder");
    }
    // A password is no argument of it.
    app.command("navis:user --password secret").await.assert_failed();
    Ok(())
}

#[tokio::test]
async fn the_panel_lists_the_commands_it_has() -> laravel::Result<()> {
    let (app, ..) = app_with(sqlite(), |panel| panel).await?;
    app.command("list")
        .await
        .assert_output_contains("Write a resource of the panel for a model")
        .assert_output_contains("Write a page of the panel, built of blocks")
        .assert_output_missing("navis:user");
    app.command("navis:user").await.assert_failed();

    let (app, ..) = app_with(sqlite(), making_users).await?;
    app.command("list")
        .await
        .assert_output_contains("Make a user who may sign in to the panel");
    Ok(())
}

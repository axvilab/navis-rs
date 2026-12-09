//! The panel's error page for a request that failed before its session started.

mod support;

use laravel::http::middleware::PreventRequestForgery;
use laravel::session::StartSession;
use laravel::testing::prelude::*;
use support::{app_routed, sqlite};

async fn missing() -> laravel::Result<String> {
    Err(laravel::abort(404))
}

/// A route under the panel's path without a session: the page is the panel's, not a bare one.
#[tokio::test]
async fn an_error_without_a_session_is_the_panels_page() -> laravel::Result<()> {
    let (app, _, _) = app_routed(
        sqlite(),
        |panel| panel,
        |route| {
            route
                .without_middleware::<StartSession>()
                .without_middleware::<PreventRequestForgery>()
                .group(|route| {
                    route.get("/admin/no-session", missing);
                });
        },
    )
    .await?;
    app.get("/admin/no-session")
        .header("accept", "text/html")
        .await
        .assert_not_found()
        .assert_see("class=\"nv-error-page\"")
        .assert_see("Page not found");
    Ok(())
}

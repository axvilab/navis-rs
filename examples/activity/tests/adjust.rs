//! What a plugin's settings and the application change of the plugin's resource.

mod support;

use laravel::auth::Access;
use laravel::model::{self, create, model};
use laravel::testing::prelude::*;
use navis::{Operation, PageContext, Panel, PanelUser, Resource};
use navis_activity::{Activities, Activity, ActivityLog};
use support::*;

user!(User, full_name);

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;
}

async fn opened(panel: Panel<User>) -> laravel::Result<(Application, User)> {
    let app = application::<model::Users<User>>("users", "full_name", panel).await?;
    let olena = app
        .scope(async || {
            create!(User {
                full_name: "Olena",
                email: "olena@example.com",
                password: "pw"
            })
            .await
        })
        .await?;
    Ok((app, olena))
}

/// The application's own rule: the plugin's lets a user delete what they did themselves.
async fn audit(cx: &PageContext<User>, operation: Operation<'_, Activity>) -> navis::Result<Access> {
    Ok(match operation {
        Operation::Delete(_) => Access::deny("The log is kept"),
        Operation::Create => false.into(),
        _ => (cx.user().name() == "Olena").into(),
    })
}

#[tokio::test]
async fn the_application_says_who_may() -> laravel::Result<()> {
    let panel = Panel::<User>::new()
        .plugin(ActivityLog::new())
        .adjust::<Activities<User>>(|log| log.allowed(audit));
    let (app, olena) = opened(panel).await?;
    app.get("/admin/activities")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_see("Shipped")
        .assert_see("The log is kept")
        .assert_dont_see("/admin/activities/create");
    app.post("/admin/activities")
        .acting_as(&olena)
        .form([("what", "Counted")])
        .await
        .assert_forbidden();
    app.post("/admin/activities/actions/delete")
        .acting_as(&olena)
        .form([("records[]", "1")])
        .await
        .assert_forbidden();
    let petro = app
        .scope(async || {
            create!(User {
                full_name: "Petro",
                email: "petro@example.com",
                password: "pw"
            })
            .await
        })
        .await?;
    app.get("/admin/activities").acting_as(&petro).await.assert_forbidden();
    app.get("/admin")
        .acting_as(&petro)
        .await
        .assert_ok()
        .assert_dont_see("/admin/activities\"");
    Ok(())
}

#[tokio::test]
async fn the_plugin_then_the_application_change_the_resource() -> laravel::Result<()> {
    // Named before the plugin, and made after its changes all the same.
    let panel = Panel::<User>::new()
        .adjust::<Activities<User>>(|log| {
            log.label("Audit entry")
                .plural_label("Audit")
                .table(|table| table.column(Activity::by).label("Done by"))
        })
        .plugin(ActivityLog::new().rows(1));
    let (app, olena) = opened(panel).await?;
    app.get("/admin/activities")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_see("Audit")
        .assert_see("Done by")
        .assert_see("?page=2")
        .assert_dont_see("Activities");
    // Without them the plugin's resource is called by its own name, whatever its user's type is.
    let (app, olena) = opened(Panel::<User>::new().plugin(ActivityLog::new())).await?;
    app.get("/admin/activities")
        .acting_as(&olena)
        .await
        .assert_see("Activities")
        .assert_dont_see("User&gt;")
        .assert_dont_see("?page=2");
    Ok(())
}

#[tokio::test]
#[should_panic(
    expected = "`adjust` changes `Activities`, which this panel doesn't have; add the plugin of `navis_activity`"
)]
async fn a_resource_without_its_plugin_stops_the_start() {
    let panel = Panel::<User>::new().adjust::<Activities<User>>(|log| log.label("Audit"));
    let _ = opened(panel).await;
}

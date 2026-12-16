//! A linked plugin that is not added.
mod support;

use laravel::model::{self, create, model};
use laravel::testing::prelude::*;
use navis::{Panel, PanelUser, Resource};
use support::*;

user!(User, full_name);

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;
}

#[tokio::test]
async fn a_plugin_that_is_not_added_leaves_nothing() -> laravel::Result<()> {
    // Linked, as its types are used.
    let _ = navis_activity::ActivityLog::<User>::new();
    let app = application::<model::Users<User>>("users", "full_name", Panel::<User>::new()).await?;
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
    for page in [
        "activities",
        "plain-activities",
        "activity-settings",
        "activities/1/signature",
    ] {
        app.get(format!("/admin/{page}"))
            .acting_as(&olena)
            .await
            .assert_not_found();
    }
    app.get("/admin")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_see("Orders")
        .assert_dont_see("ctivit")
        .assert_dont_see("Log files");
    app.get("/logs").await.assert_not_found();
    Ok(())
}

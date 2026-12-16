//! One plugin in the panels of two applications, each with a type of user of its own.

mod support;

use laravel::model::{self, create, model};
use laravel::testing::prelude::*;
use navis::{Language, Panel, PanelUser, Relations, Resource, url};
use navis_activity::{Activities, Activity, ActivityLog, Keeps, activity_settings, signature};
use support::*;

user!(User, full_name);
user!(Officer, badge_name);

pub struct Orders;

#[navis::resource(relations(activities))]
impl Resource for Orders {
    type Model = Order;

    fn relations(relations: Relations<Order>) -> Relations<Order> {
        relations.list(Order::activities)
    }
}

/// What the plugin does for a user named Olena.
async fn works<U: PanelUser>(app: &Application, olena: &U) -> laravel::Result<()> {
    // The list: `query` hides the secret, the badge knows the user, the action and column show.
    app.get("/admin/activities")
        .acting_as(olena)
        .await
        .assert_ok()
        .assert_see("Shipped")
        .assert_dont_see("secret of")
        .assert_see("Sign")
        .assert_see("for Olena")
        .assert_see("settings badge")
        .assert_see("Log files");
    app.get("/admin/activities/3").acting_as(olena).await.assert_not_found();
    // `store` writes who did it; `allowed` lets only them delete it.
    app.post("/admin/activities")
        .acting_as(olena)
        .form([("what", "Counted")])
        .await
        .assert_redirect();
    let counted = app
        .scope(async || Activity::query().filter(Activity::what.eq("Counted")).first().await)
        .await?
        .expect("the activity is stored");
    assert_eq!(counted.by, "Olena");
    let signed = app
        .post("/admin/activities/actions/sign")
        .acting_as(olena)
        .form([("records[]", "1")])
        .await;
    signed.assert_redirect();
    app.get("/admin/activities")
        .acting_as(olena)
        .with_cookies_from(&signed)
        .await
        .assert_see("Signed by Olena");
    // The pages, and the addresses built in them.
    app.get("/admin/activity-settings")
        .acting_as(olena)
        .await
        .assert_ok()
        .assert_see("Hello Olena")
        .assert_see("/admin/activities");
    app.get("/admin/activities/1/signature")
        .acting_as(olena)
        .await
        .assert_ok()
        .assert_see("Shipped")
        .assert_see("/admin/activities/1/signature");
    assert_eq!(url::list::<Activities<U>>().as_str(), "/admin/activities");
    assert_eq!(url::page::<activity_settings>().as_str(), "/admin/activity-settings");
    assert_eq!(
        url::record_page::<signature<U>>(&counted).as_str(),
        "/admin/activities/4/signature"
    );
    // A list of the plugin's resource under the application's record, with its scope.
    app.get("/admin/orders/1")
        .acting_as(olena)
        .await
        .assert_ok()
        .assert_see("Shipped")
        .assert_dont_see("Paid");
    // What the plugin registered from inside the panel's own `register`.
    app.get("/logs").await.assert_ok().assert_see("the log files");
    let kept = app
        .scope(async || laravel::container::resolve::<Keeps>().await.map(|keeps| keeps.0))
        .await?;
    assert_eq!(kept, 90);
    Ok(())
}

#[tokio::test]
async fn a_plugin_works_for_users() -> laravel::Result<()> {
    let panel = Panel::<User>::new()
        .plugin(ActivityLog::new().keep(90))
        .languages([Language::En, Language::Uk]);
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
    works(&app, &olena).await
}

#[tokio::test]
async fn a_plugin_works_for_officers() -> laravel::Result<()> {
    let panel = Panel::<Officer>::new().plugin(ActivityLog::new().keep(90));
    let app = application::<model::Users<Officer>>("officers", "badge_name", panel).await?;
    let olena = app
        .scope(async || {
            create!(Officer {
                badge_name: "Olena",
                email: "olena@example.com",
                password: "pw"
            })
            .await
        })
        .await?;
    works(&app, &olena).await?;
    let barred = app
        .scope(async || {
            create!(Officer {
                badge_name: "Barred",
                email: "b@example.com",
                password: "pw"
            })
            .await
        })
        .await?;
    app.get("/admin/activity-settings")
        .acting_as(&barred)
        .await
        .assert_forbidden();
    Ok(())
}

//! Pages a plugin adds to the records of the application's resources, and an action it adds to
//! one of them.

mod support;

use laravel::container::Registrar;
use laravel::db::Builder;
use laravel::foundation::ServiceProvider;
use laravel::model::{self, create, model};
use laravel::testing::prelude::*;
use navis::block::{InputForm, Live, Text};
use navis::{
    Action, AnyRecord, Done, Extension, Operation, Page, PageContext, Panel, PanelUser, Plugin, RecordContext, Records,
    Resource,
};
use navis_activity::{Activities, Activity, ActivityLog};
use support::*;

user!(User, full_name);

pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;

    fn title(order: &Order) -> String {
        format!("Order {}", order.reference)
    }

    fn query(query: Builder<Order>, _user: &User) -> Builder<Order> {
        query.filter(Order::reference.ne("hidden"))
    }

    async fn allowed(_cx: &PageContext<User>, operation: Operation<'_, Order>) -> bool {
        !matches!(operation, Operation::View(order) if order.reference == "sealed")
    }
}

/// Another resource of the same panel.
pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

async fn opened(panel: Panel<User>) -> laravel::Result<(Application, User)> {
    let app = application::<model::Users<User>>("users", "full_name", panel).await?;
    let olena = app
        .scope(async || {
            create!(User {
                full_name: "Barred",
                email: "barred@example.com",
                password: "pw"
            })
            .await?;
            for reference in ["hidden", "sealed"] {
                create!(Order { reference: reference }).await?;
            }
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

fn logged(on: Records) -> Panel<User> {
    Panel::<User>::new().plugin(ActivityLog::new().on(on))
}

#[tokio::test]
async fn a_tab_is_on_the_records_it_is_for() -> laravel::Result<()> {
    let (app, olena) = opened(logged(Records::of::<Orders>())).await?;
    // The record's own page leads to it, and it draws what happened to this record only.
    app.get("/admin/orders/1")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/orders/1/history\"");
    app.get("/admin/orders/1/history")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_see("History of Order A-1")
        .assert_see("Shipped")
        .assert_dont_see("Paid");
    // Nowhere else.
    app.get("/admin/users/1")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_dont_see("/admin/users/1/history");
    app.get("/admin/users/1/history")
        .acting_as(&olena)
        .await
        .assert_not_found();
    Ok(())
}

#[tokio::test]
async fn every_resource_has_it_the_plugins_own_too() -> laravel::Result<()> {
    let (app, olena) = opened(logged(Records::every())).await?;
    for record in ["orders/1", "users/1", "activities/1"] {
        app.get(format!("/admin/{record}/history"))
            .acting_as(&olena)
            .await
            .assert_ok()
            .assert_see("History of");
    }
    Ok(())
}

#[tokio::test]
async fn it_shows_no_record_the_user_may_not_see() -> laravel::Result<()> {
    let (app, olena) = opened(logged(Records::of::<Orders>())).await?;
    app.get("/admin/orders/2/history")
        .acting_as(&olena)
        .await
        .assert_not_found();
    app.get("/admin/orders/3/history")
        .acting_as(&olena)
        .await
        .assert_forbidden();
    app.get("/admin/orders/99/history")
        .acting_as(&olena)
        .await
        .assert_not_found();
    app.get("/admin/orders/1/history").await.assert_redirect();
    // Its own `allowed` keeps it from a user, and out of the tabs.
    let barred = app.scope(async || User::query().find_or_fail(1).await).await?;
    app.get("/admin/orders/1/history")
        .acting_as(&barred)
        .await
        .assert_forbidden();
    app.get("/admin/orders/1")
        .acting_as(&barred)
        .await
        .assert_ok()
        .assert_dont_see("/admin/orders/1/history");
    Ok(())
}

/// A plugin whose page has a form and a live block, and which adds an action to the orders.
pub struct Notes;

impl ServiceProvider for Notes {
    /// It writes to the log's table.
    fn register(&self, app: &mut Registrar) {
        app.migrations().add(navis_activity::migrations());
    }
}

impl Plugin<User> for Notes {
    const NAME: &'static str = "notes";

    fn extend(&self, panel: Extension<User>) -> Extension<User> {
        panel
            .record_page::<notes>(Records::of::<Orders>().and::<Users>())
            .adjust::<Orders>(|orders| {
                orders.actions(|actions| {
                    actions
                        .row(Action::new("Note").on_record().run(note_order))
                        .without_delete()
                })
            })
    }
}

async fn note_order(cx: RecordContext<User, Order>) -> navis::Result<Done> {
    let what = format!("Noted {}", cx.record().reference);
    create!(Activity {
        what: what,
        by: cx.user().name()
    })
    .await?;
    Ok(Done::notice("Noted"))
}

#[laravel::input]
#[validate(anyone)]
pub struct Note {
    #[validate(required)]
    pub text: String,
}

#[navis::page]
async fn notes(_cx: PageContext<User>, record: AnyRecord) -> navis::Result<Page> {
    let kind = if record.downcast::<Order>().is_some() {
        "an order"
    } else {
        "another"
    };
    Ok(Page::new("Notes")
        .add(Text::new(format!("{kind} of {}, {}", record.resource(), record.key())))
        .add(Live::new(latest_note))
        .add(InputForm::new().run(add_note)))
}

async fn latest_note(record: AnyRecord) -> navis::Result<Text> {
    Ok(Text::new(format!("Latest about {}", record.title())))
}

async fn add_note(cx: PageContext<User>, record: AnyRecord, input: Note) -> navis::Result<Done> {
    let what = format!("{} on {} {}", input.text, record.morph_name(), record.key());
    create!(Activity {
        what: what,
        by: cx.user().name()
    })
    .await?;
    Ok(Done::notice("Added"))
}

async fn written(app: &Application, what: &'static str) -> laravel::Result<bool> {
    app.scope(async || Activity::query().filter(Activity::what.eq(what)).exists().await)
        .await
}

#[tokio::test]
async fn its_form_and_its_live_block_take_the_record() -> laravel::Result<()> {
    let (app, olena) = opened(Panel::<User>::new().plugin(Notes)).await?;
    app.get("/admin/orders/1/notes")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_see("an order of orders, 1")
        .assert_see("Latest about Order A-1");
    app.get("/admin/users/1/notes")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_see("another of users, 1");
    app.get("/admin/orders/1/notes?_part=latest_note")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_see("Latest about Order A-1")
        .assert_dont_see("nv-page-title");
    app.post("/admin/orders/1/notes")
        .acting_as(&olena)
        .form([("_form", "add_note"), ("text", "Call back")])
        .await
        .assert_redirect_to("/admin/orders/1/notes");
    assert!(written(&app, "Call back on order 1").await?);
    // A record the user may not see takes no form either.
    app.post("/admin/orders/3/notes")
        .acting_as(&olena)
        .form([("_form", "add_note"), ("text", "Sealed")])
        .await
        .assert_forbidden();
    assert!(!written(&app, "Sealed on order 3").await?);
    Ok(())
}

#[tokio::test]
async fn a_plugin_adds_an_action_to_the_applications_resource() -> laravel::Result<()> {
    let (app, olena) = opened(Panel::<User>::new().plugin(Notes)).await?;
    app.get("/admin/orders")
        .acting_as(&olena)
        .await
        .assert_ok()
        .assert_see("Note")
        .assert_dont_see("/admin/orders/actions/delete");
    app.post("/admin/orders/actions/note")
        .acting_as(&olena)
        .form([("records[]", "1")])
        .await
        .assert_redirect();
    assert!(written(&app, "Noted A-1").await?);
    Ok(())
}

pub struct Archived;

#[navis::resource(plugin)]
impl Resource for Archived {
    type Model = Order;
}

#[tokio::test]
#[should_panic(
    expected = "the plugin `navis-activity` adds the page `history` to the records of `Archived`, which this panel doesn't have"
)]
async fn a_resource_the_panel_lacks_stops_the_start() {
    let _ = opened(logged(Records::of::<Orders>().and::<Archived>())).await;
}

#[navis::page(plugin, resource = Activities<User>, slug = "history")]
async fn changes_of_the_log(_cx: RecordContext<User, Activity>) -> navis::Result<Page> {
    Ok(Page::new("Changes"))
}

struct Twice;

impl ServiceProvider for Twice {}

impl Plugin<User> for Twice {
    const NAME: &'static str = "twice";

    fn extend(&self, panel: Extension<User>) -> Extension<User> {
        panel.page::<changes_of_the_log>()
    }
}

#[tokio::test]
#[should_panic(
    expected = "the plugin `navis-activity` adds a page at `history` to the records of `activities`, which has a page there already"
)]
async fn two_pages_at_one_address_stop_the_start() {
    let _ = opened(logged(Records::every()).plugin(Twice)).await;
}

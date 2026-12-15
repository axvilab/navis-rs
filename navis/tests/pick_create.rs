//! A belongs-to's field marked creatable offers a button that creates a related record in the
//! related resource's own form, over the form with the script and as a page without it, and
//! picks the new record, keeping what the form held.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{BelongsTo, create, model};
use laravel::testing::prelude::*;
use navis::{Action, Filled, Form, Resource, Values};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Team {
    pub id: i64,
    pub name: String,
}

#[laravel::input(fills = Team)]
#[validate(anyone)]
pub struct StoreTeam {
    #[validate(required)]
    pub name: String,
}

/// Anyone sees the teams; clerks don't create them.
pub struct TeamPolicy;

#[laravel::auth::policy]
impl TeamPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn create(user: &User) -> bool {
        !user.is_clerk
    }
    pub fn view(_user: &User, _record: &Team) -> bool {
        true
    }
    pub fn update(_user: &User, _record: &Team) -> bool {
        true
    }
    pub fn delete(_user: &User, _record: &Team) -> bool {
        true
    }
}

pub struct Teams;

#[navis::resource(input = StoreTeam, policy = TeamPolicy)]
impl Resource for Teams {
    type Model = Team;

    fn form(form: Form<Team>) -> Form<Team> {
        form.field(Team::name).suffix_action(
            Action::new("Suggest")
                .run_form(async |_: Option<Team>, _: Values<Team>| Ok(Filled::set(Team::name, "Suggested"))),
        )
    }
}

#[model]
pub struct Ticket {
    pub id: i64,
    pub team_id: i64,
    pub title: String,
    #[belongs_to(foreign_key = "team_id")]
    pub team: BelongsTo<Team>,
}

#[laravel::input(fills = Ticket)]
#[validate(anyone)]
pub struct StoreTicket {
    #[validate(required)]
    pub title: String,
    pub team_id: i64,
}

pub struct Tickets;

#[navis::resource(input = StoreTicket, relations(team))]
impl Resource for Tickets {
    type Model = Ticket;

    fn form(form: Form<Ticket>) -> Form<Ticket> {
        form.field(Ticket::title).field(Ticket::team).creatable(true)
    }
}

/// The tables, `count` teams and a ticket of the first; the admin, and a clerk.
async fn desk(connection: ConnectionConfig, count: i64) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("teams", |table| {
                        table.id();
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("tickets", |table| {
                        table.id();
                        table.big_integer("team_id");
                        table.string("title");
                    })
                    .await
            })
            .await?;
            teams(1, count).await?;
            create!(Ticket {
                team_id: 1,
                title: "Printer"
            })
            .await?;
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_admin: true,
                is_clerk: true,
                password: "demo-password"
            })
            .await
        })
        .await?;
    Ok((app, admin, clerk))
}

/// Teams numbered `from` to `to`.
async fn teams(from: i64, to: i64) -> laravel::Result<()> {
    for number in from..=to {
        create!(Team {
            name: format!("Team {number:02}")
        })
        .await?;
    }
    Ok(())
}

async fn the_button_shows_to_those_who_may_create(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = desk(connection, 3).await?;
    app.get("/admin/tickets/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(
            "data-pick-create=\"/admin/teams/create?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&amp;pick_field=team_id\"",
        )
        .assert_see("formaction=\"/admin/tickets/1/fields/team_id/pick?new=1\"")
        .assert_see("aria-label=\"Team: new record\"");
    // The button names what it creates, in every language.
    app.get("/admin/tickets/1/edit")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_see("aria-label=\"Team: новий запис\"");
    app.get("/admin/tickets/create").acting_as(&admin).await.assert_see(
        "data-pick-create=\"/admin/teams/create?pick_for=%2Fadmin%2Ftickets%2Fcreate&amp;pick_field=team_id\"",
    );
    app.get("/admin/tickets/1/edit")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_dont_see("data-pick-create");
    Ok(())
}

async fn with_the_script_the_new_record_is_picked_in_place(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection, 3).await?;
    let pick_for = [("_pick_for", "/admin/tickets/1/edit"), ("_pick_field", "team_id")];
    app.get("/admin/teams/create?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&pick_field=team_id")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay-pick")
        .await
        .assert_ok()
        .assert_see("id=\"nv-pick-dialog\"")
        .assert_see("id=\"nv-pick-form\"")
        .assert_see("<input type=\"hidden\" name=\"_pick_for\" value=\"/admin/tickets/1/edit\">")
        .assert_dont_see("_another");
    // What is wrong comes back in the same dialog.
    app.post("/admin/teams")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-pick-form")
        .form([("name", ""), pick_for[0], pick_for[1]])
        .await
        .assert_status(422)
        .assert_see("id=\"nv-pick-form\"")
        .assert_see("name=\"_pick_field\" value=\"team_id\"");
    let made = app
        .post("/admin/teams")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-pick-form")
        .form([("name", "Support"), pick_for[0], pick_for[1]])
        .await;
    made.assert_ok()
        .assert_header("hx-reswap", "none")
        .assert_header_contains(
            "hx-trigger",
            "\"navis:picked\":{\"field\":\"team_id\",\"value\":\"4\",\"title\":\"Support\",\"edit\":null}",
        );
    app.assert_database_has("teams", serde_json::json!({ "id": 4, "name": "Support" }))
        .await;
    // Nothing else changed: the ticket waits for its form.
    app.assert_database_has("tickets", serde_json::json!({ "id": 1, "team_id": 1 }))
        .await;
    Ok(())
}

async fn without_the_script_the_form_comes_back_with_the_new_record(
    connection: ConnectionConfig,
) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection, 3).await?;
    let new = app
        .post("/admin/tickets/1/fields/team_id/pick?new=1")
        .acting_as(&admin)
        .form([("title", "Still typing"), ("team_id", "1")])
        .await;
    new.assert_redirect_to("/admin/teams/create?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&pick_field=team_id");
    app.get("/admin/teams/create?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&pick_field=team_id")
        .acting_as(&admin)
        .with_cookies_from(&new)
        .await
        .assert_ok()
        .assert_see("id=\"nv-page-form\"")
        .assert_see("name=\"_pick_for\" value=\"/admin/tickets/1/edit\"")
        // Cancel and the way back go back to choosing.
        .assert_see_in_order(&[
            "href=\"/admin/pick/tickets/team_id?key=1&amp;back=%2Fadmin%2Ftickets%2F1%2Fedit\"",
            "href=\"/admin/pick/tickets/team_id?key=1&amp;back=%2Fadmin%2Ftickets%2F1%2Fedit\"",
        ]);
    let made = app
        .post("/admin/teams")
        .acting_as(&admin)
        .with_cookies_from(&new)
        .form([
            ("name", "Support"),
            ("_pick_for", "/admin/tickets/1/edit"),
            ("_pick_field", "team_id"),
        ])
        .await;
    made.assert_redirect_to("/admin/tickets/1/edit?_picked%5Bteam_id%5D=4");
    app.get("/admin/tickets/1/edit?_picked%5Bteam_id%5D=4")
        .acting_as(&admin)
        .with_cookies_from(&made)
        .await
        .assert_ok()
        .assert_see("value=\"Still typing\"")
        .assert_see("<option value=\"4\" selected>Support</option>");
    // The picker's own page offers the same.
    app.get("/admin/pick/tickets/team_id?key=1&back=%2Fadmin%2Ftickets%2F1%2Fedit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/teams/create?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&amp;pick_field=team_id\"")
        .assert_see("Team: new record");
    Ok(())
}

async fn a_target_that_doesnt_pick_is_ignored(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = desk(connection, 3).await?;
    for (form, field) in [
        ("//elsewhere.example/admin/tickets/1/edit", "team_id"),
        ("/admin/tickets/1/edit", "title"),
        ("/admin/teams/create", "name"),
        ("/admin/tickets/1/delete", "team_id"),
    ] {
        app.post("/admin/teams")
            .acting_as(&admin)
            .form([("name", "Elsewhere"), ("_pick_for", form), ("_pick_field", field)])
            .await
            .assert_redirect_to("/admin/teams");
    }
    // Someone who may not create gets no form for it.
    app.get("/admin/teams/create?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&pick_field=team_id")
        .acting_as(&clerk)
        .await
        .assert_status(403);
    app.get("/admin/pick/tickets/team_id?back=%2Fadmin%2Ftickets%2F1%2Fedit&key=1")
        .acting_as(&clerk)
        .await
        .assert_dont_see("Team: new record");
    Ok(())
}

/// The button costs no query, however many records.
async fn the_button_costs_nothing(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection, 3).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/teams").acting_as(&admin).await.assert_ok();
    app.get("/admin/tickets").acting_as(&admin).await.assert_ok();
    let count = async || {
        let (page, queries) = log.count(app.get("/admin/tickets/1/edit").acting_as(&admin)).await;
        page.assert_ok().assert_see("data-pick-create");
        queries
    };
    let few = count().await;
    app.scope(async || teams(4, 50).await).await?;
    let many = count().await;
    assert_queries("the edit page with a creatable picker", &few, &many, 3);
    Ok(())
}

/// A name with control characters, such as DEL pasted from elsewhere, still comes back to the
/// picker: the header that carries it escapes them.
async fn a_title_with_control_characters_is_picked(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection, 3).await?;
    let pick_for = [("_pick_for", "/admin/tickets/1/edit"), ("_pick_field", "team_id")];
    let made = app
        .post("/admin/teams")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-pick-form")
        .form([("name", "Acme\u{7f}\u{1}\u{85}\u{9f}Co"), pick_for[0], pick_for[1]])
        .await;
    made.assert_ok()
        .assert_header_contains("hx-trigger", "\"title\":\"Acme\\u007f\\u0001\\u0085\\u009fCo\"");
    app.assert_database_count("teams", 4).await;
    Ok(())
}

/// A field's action in the form opened from a picker draws it again still made for that picker.
async fn a_fields_action_keeps_the_picker(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = desk(connection, 3).await?;
    let sent = [
        ("name", ""),
        ("_pick_for", "/admin/tickets/1/edit"),
        ("_pick_field", "team_id"),
    ];
    app.post("/admin/teams/fields/name/suggest")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-pick-form")
        .form(sent)
        .await
        .assert_ok()
        .assert_see("id=\"nv-pick-form\"")
        .assert_see("value=\"Suggested\"")
        .assert_see("name=\"_pick_for\" value=\"/admin/tickets/1/edit\"")
        .assert_see("name=\"_pick_field\" value=\"team_id\"");
    app.post("/admin/teams/fields/name/suggest")
        .acting_as(&admin)
        .form(sent)
        .await
        .assert_redirect_to("/admin/teams/create?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&pick_field=team_id");
    Ok(())
}

on_each_database! {
    a_fields_action_keeps_the_picker => "navis_pick_create_7",
    the_button_shows_to_those_who_may_create => "navis_pick_create_1",
    with_the_script_the_new_record_is_picked_in_place => "navis_pick_create_2",
    without_the_script_the_form_comes_back_with_the_new_record => "navis_pick_create_3",
    a_target_that_doesnt_pick_is_ignored => "navis_pick_create_4",
    the_button_costs_nothing => "navis_pick_create_5",
    a_title_with_control_characters_is_picked => "navis_pick_create_6",
}

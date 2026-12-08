//! A belongs-to's field marked editable offers a button that changes the picked record in the
//! related resource's own form, over the form with the script and as a page without it, and
//! shows the record under its new title, keeping what the form held. Whether pickers create and
//! change records is the panel's, a form's or a field's word, the nearest winning.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{BelongsTo, create, model};
use laravel::testing::prelude::*;
use navis::{Form, Language, Resource};
use support::{QueryLog, User, app, app_with, assert_queries, on_each_database};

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

/// Anyone sees and creates teams; clerks change none, and nobody changes a locked one.
pub struct TeamPolicy;

#[laravel::auth::policy]
impl TeamPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn view(user: &User, team: &Team) -> bool {
        !user.is_clerk && !team.name.starts_with("Locked")
    }
    pub fn update(user: &User, team: &Team) -> bool {
        !user.is_clerk && !team.name.starts_with("Locked")
    }
    pub fn delete(_user: &User, _record: &Team) -> bool {
        true
    }
}

pub struct Teams;

#[navis::resource(input = StoreTeam, policy = TeamPolicy)]
impl Resource for Teams {
    type Model = Team;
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

/// The field says: editable.
#[navis::resource(input = StoreTicket, relations(team))]
impl Resource for Tickets {
    type Model = Ticket;

    fn form(form: Form<Ticket>) -> Form<Ticket> {
        form.field(Ticket::title).field(Ticket::team).editable(true)
    }
}

#[model]
pub struct Note {
    pub id: i64,
    pub team_id: i64,
    #[belongs_to(foreign_key = "team_id")]
    pub team: BelongsTo<Team>,
}

#[laravel::input(fills = Note)]
#[validate(anyone)]
pub struct StoreNote {
    pub team_id: i64,
}

pub struct Notes;

/// The form says: its pickers create and change records; this field doesn't change them.
#[navis::resource(input = StoreNote, relations(team))]
impl Resource for Notes {
    type Model = Note;

    fn form(form: Form<Note>) -> Form<Note> {
        form.creatable_pickers(true)
            .editable_pickers(true)
            .field(Note::team)
            .editable(false)
    }
}

#[model]
pub struct Memo {
    pub id: i64,
    pub team_id: i64,
    #[belongs_to(foreign_key = "team_id")]
    pub team: BelongsTo<Team>,
}

#[laravel::input(fills = Memo)]
#[validate(anyone)]
pub struct StoreMemo {
    pub team_id: i64,
}

pub struct Memos;

/// Says nothing: the panel's word.
#[navis::resource(input = StoreMemo, relations(team))]
impl Resource for Memos {
    type Model = Memo;
}

/// The tables, `count` teams and a locked one, a ticket of the first team and one of the locked
/// team, a note and a memo; the admin, and a clerk.
async fn desk(app: &Application, count: i64) -> laravel::Result<User> {
    app.scope(async || {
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
                .await?;
            tx.schema()
                .create("notes", |table| {
                    table.id();
                    table.big_integer("team_id");
                })
                .await?;
            tx.schema()
                .create("memos", |table| {
                    table.id();
                    table.big_integer("team_id");
                })
                .await
        })
        .await?;
        teams(1, count).await?;
        let locked = create!(Team { name: "Locked team" }).await?;
        create!(Ticket {
            team_id: 1,
            title: "Printer"
        })
        .await?;
        create!(Ticket {
            team_id: locked.id,
            title: "Door"
        })
        .await?;
        create!(Note { team_id: 1 }).await?;
        create!(Memo { team_id: 1 }).await?;
        create!(User {
            name: "Clerk",
            email: "clerk@example.com",
            is_admin: true,
            is_clerk: true,
            password: "demo-password"
        })
        .await
    })
    .await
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

const EDIT_URL: &str =
    "data-pick-edit=\"/admin/teams/{key}/edit?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&amp;pick_field=team_id\"";

async fn the_button_follows_the_record_picked(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = desk(&app, 3).await?;
    app.get("/admin/tickets/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(EDIT_URL)
        .assert_see("formaction=\"/admin/tickets/1/fields/team_id/pick?edit=1\"")
        .assert_see("data-pick-key=\"1\"")
        .assert_see("aria-label=\"Team: edit\"")
        // Each record says whether it may be changed.
        .assert_see("<option value=\"1\" selected data-edit=\"1\">Team 01</option>")
        .assert_see("<option value=\"4\">Locked team</option>")
        // The field says nothing about creating, and neither does the panel.
        .assert_dont_see("data-pick-create");
    app.get("/admin/tickets/1/edit")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_see("aria-label=\"Team: редагування\"");
    // A record the user may not change: the button waits, hidden.
    app.get("/admin/tickets/2/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-pick-edit=\"/admin/teams/{key}/edit?pick_for=%2Fadmin%2Ftickets%2F2%2Fedit&amp;pick_field=team_id\" hidden=\"\"");
    // Nothing picked yet.
    app.get("/admin/tickets/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("pick_for=%2Fadmin%2Ftickets%2Fcreate&amp;pick_field=team_id\" hidden=\"\"");
    app.get("/admin/tickets/1/edit")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_dont_see("data-pick-key")
        .assert_dont_see("data-edit=");
    // The records found as the user types say the same.
    app.get("/admin/pick/tickets/team_id?key=1")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await
        .assert_ok()
        .assert_see("<option value=\"2\" data-edit=\"2\">Team 02</option>")
        .assert_see("<option value=\"4\">Locked team</option>");
    Ok(())
}

async fn with_the_script_the_changed_record_shows_in_place(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    desk(&app, 3).await?;
    let pick_for = [("_pick_for", "/admin/tickets/1/edit"), ("_pick_field", "team_id")];
    app.get("/admin/teams/1/edit?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&pick_field=team_id")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay-pick")
        .await
        .assert_ok()
        .assert_see("id=\"nv-pick-dialog\"")
        .assert_see("id=\"nv-pick-form\"")
        .assert_see("<input type=\"hidden\" name=\"_pick_for\" value=\"/admin/tickets/1/edit\">")
        .assert_see("value=\"Team 01\"")
        // The record is changed here, not deleted.
        .assert_dont_see("actions/delete");
    app.post("/admin/teams/1")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-pick-form")
        .form([("name", ""), pick_for[0], pick_for[1]])
        .await
        .assert_status(422)
        .assert_see("id=\"nv-pick-form\"")
        .assert_see("name=\"_pick_field\" value=\"team_id\"");
    app.post("/admin/teams/1")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-pick-form")
        .form([("name", "Support"), pick_for[0], pick_for[1]])
        .await
        .assert_ok()
        .assert_header("hx-reswap", "none")
        .assert_header_contains(
            "hx-trigger",
            "\"navis:picked\":{\"field\":\"team_id\",\"value\":\"1\",\"title\":\"Support\",\"edit\":\"1\"}",
        )
        .assert_header_contains("hx-trigger", "Saved");
    app.assert_database_has("teams", serde_json::json!({ "id": 1, "name": "Support" }))
        .await;
    Ok(())
}

async fn without_the_script_the_form_comes_back_with_the_changed_record(
    connection: ConnectionConfig,
) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    desk(&app, 3).await?;
    let edit = app
        .post("/admin/tickets/1/fields/team_id/pick?edit=1")
        .acting_as(&admin)
        .form([("title", "Still typing"), ("team_id", "2")])
        .await;
    edit.assert_redirect_to("/admin/teams/2/edit?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&pick_field=team_id");
    app.get("/admin/teams/2/edit?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&pick_field=team_id")
        .acting_as(&admin)
        .with_cookies_from(&edit)
        .await
        .assert_ok()
        .assert_see("id=\"nv-page-form\"")
        .assert_see("name=\"_pick_for\" value=\"/admin/tickets/1/edit\"")
        // Cancel and the way back go back to the form, with what it held.
        .assert_see_in_order(&[
            "href=\"/admin/tickets/1/edit?_picked%5Bteam_id%5D=2\"",
            "href=\"/admin/tickets/1/edit?_picked%5Bteam_id%5D=2\"",
        ]);
    let saved = app
        .post("/admin/teams/2")
        .acting_as(&admin)
        .with_cookies_from(&edit)
        .form([
            ("name", "Support"),
            ("_pick_for", "/admin/tickets/1/edit"),
            ("_pick_field", "team_id"),
        ])
        .await;
    saved.assert_redirect_to("/admin/tickets/1/edit?_picked%5Bteam_id%5D=2");
    app.get("/admin/tickets/1/edit?_picked%5Bteam_id%5D=2")
        .acting_as(&admin)
        .with_cookies_from(&saved)
        .await
        .assert_ok()
        .assert_see("value=\"Still typing\"")
        .assert_see("<option value=\"2\" selected data-edit=\"2\">Support</option>");
    // A record the user may not change: the form again, as it was.
    let locked = app
        .post("/admin/tickets/1/fields/team_id/pick?edit=1")
        .acting_as(&admin)
        .form([("title", "Still typing"), ("team_id", "4")])
        .await;
    locked.assert_redirect_to("/admin/tickets/1/edit?_picked%5Bteam_id%5D=4");
    Ok(())
}

async fn a_target_that_doesnt_edit_is_ignored(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = desk(&app, 3).await?;
    for (form, field) in [
        ("//elsewhere.example/admin/tickets/1/edit", "team_id"),
        ("/admin/tickets/1/edit", "title"),
        // Its field doesn't change records.
        ("/admin/notes/1/edit", "team_id"),
        ("/admin/memos/1/edit", "team_id"),
    ] {
        app.post("/admin/teams/1")
            .acting_as(&admin)
            .form([("name", "Elsewhere"), ("_pick_for", form), ("_pick_field", field)])
            .await
            .assert_redirect_to("/admin/teams");
    }
    // Someone who may not change the record gets no form for it.
    app.get("/admin/teams/4/edit?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&pick_field=team_id")
        .acting_as(&admin)
        .await
        .assert_status(403);
    app.get("/admin/teams/1/edit?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&pick_field=team_id")
        .acting_as(&clerk)
        .await
        .assert_status(403);
    Ok(())
}

async fn the_nearest_word_wins(connection: ConnectionConfig) -> laravel::Result<()> {
    // The panel says nothing: a form's word and a field's.
    let (app, admin, _) = app(connection).await?;
    desk(&app, 3).await?;
    app.get("/admin/notes/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-pick-create")
        .assert_dont_see("data-pick-edit");
    app.get("/admin/memos/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("data-pick-create")
        .assert_dont_see("data-pick-edit");
    Ok(())
}

async fn the_panel_says_for_every_picker(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app_with(connection, |panel| panel.creatable_pickers(true).editable_pickers(true)).await?;
    desk(&app, 3).await?;
    app.get("/admin/memos/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-pick-create")
        .assert_see("data-pick-edit");
    // The field's word stands.
    app.get("/admin/notes/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-pick-create")
        .assert_dont_see("data-pick-edit");
    app.get("/admin/tickets/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-pick-create")
        .assert_see("data-pick-edit");
    Ok(())
}

/// The button and each record's word on it cost no query, however many records.
async fn the_button_costs_nothing(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    desk(&app, 3).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/teams").acting_as(&admin).await.assert_ok();
    app.get("/admin/tickets").acting_as(&admin).await.assert_ok();
    let count = async || {
        let (page, queries) = log.count(app.get("/admin/tickets/1/edit").acting_as(&admin)).await;
        page.assert_ok().assert_see("data-pick-key");
        queries
    };
    let few = count().await;
    app.scope(async || teams(5, 49).await).await?;
    let many = count().await;
    assert_queries("the edit page with an editable picker", &few, &many, 3);
    Ok(())
}

/// A language's own phrase for changing a record wins; else every language names the record
/// and "edit", which reads right whatever the language does to nouns.
async fn the_button_names_the_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app_with(connection, |panel| {
        panel
            .translations(Language::En, r#"{ "Edit team": "Rename the team" }"#)
            .translations(Language::De, r#"{ "Edit team": "Team bearbeiten" }"#)
    })
    .await?;
    desk(&app, 3).await?;
    let label = async |lang: &str, label: &str| {
        app.get("/admin/tickets/1/edit")
            .acting_as(&admin)
            .header("accept-language", lang)
            .await
            .assert_ok()
            .assert_see(&format!("aria-label=\"{label}\""));
    };
    label("en", "Rename the team").await;
    label("de", "Team bearbeiten").await;
    // German's phrase isn't borrowed by another language.
    for (lang, text) in [
        ("uk", "Team: редагування"),
        ("es", "Team: editar"),
        ("fr", "Team : modifier"),
        ("it", "Team: modifica"),
        ("ja", "Team: 編集"),
        ("nl", "Team: bewerken"),
        ("pl", "Team: edycja"),
        ("pt-BR", "Team: editar"),
        ("tr", "Team: düzenleme"),
        ("zh-CN", "Team: 编辑"),
    ] {
        label(lang, text).await;
    }
    Ok(())
}

on_each_database! {
    the_button_names_the_record => "navis_pick_edit_8",
    the_button_follows_the_record_picked => "navis_pick_edit_1",
    with_the_script_the_changed_record_shows_in_place => "navis_pick_edit_2",
    without_the_script_the_form_comes_back_with_the_changed_record => "navis_pick_edit_3",
    a_target_that_doesnt_edit_is_ignored => "navis_pick_edit_4",
    the_nearest_word_wins => "navis_pick_edit_5",
    the_panel_says_for_every_picker => "navis_pick_edit_6",
    the_button_costs_nothing => "navis_pick_edit_7",
}

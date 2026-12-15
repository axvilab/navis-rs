//! A dialog opened over a page, or over another dialog, sends its own record's forms: the ids of
//! the forms its header's buttons send are its own, so the page under it, with forms of the same
//! kind for another record, is never sent instead. No page or dialog repeats an id.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::prelude::*;
use navis::{
    Action, Actions, Done, Filled, Form, Place, RecordContext, RecordView, Relations, Resource, Table, Values, Window,
};
use support::{User, app, on_each_database};

#[model]
pub struct Team {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub tickets: HasMany<Ticket>,
}

#[laravel::input(fills = Team)]
#[validate(anyone)]
pub struct StoreTeam {
    #[validate(required)]
    pub name: String,
}

/// Teams, each with its tickets under its form and on its page, and an action; the name has an
/// action of its own.
pub struct Teams;

#[navis::resource(input = StoreTeam, relations(tickets))]
impl Resource for Teams {
    type Model = Team;

    fn form(form: Form<Team>) -> Form<Team> {
        form.window(Window::new().description("Who answers the tickets."))
            .field(Team::name)
            .suffix_action(
                Action::new("Shout")
                    .run_form(async |_: Option<Team>, _: Values<Team>| Ok(Filled::set(Team::name, "TEAM"))),
            )
    }

    fn relations(relations: Relations<Team>) -> Relations<Team> {
        relations.list(Team::tickets)
    }

    fn actions(actions: Actions<Team>) -> Actions<Team> {
        actions.row(
            Action::new("Rename")
                .on_record()
                .run(async |_: RecordContext<User, Team>| Ok(Done::notice("Renamed"))),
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

/// Tickets, read and changed in dialogs, with an action of their own; the form creates a team in
/// the picker's dialog.
pub struct Tickets;

#[navis::resource(input = StoreTicket, relations(team))]
impl Resource for Tickets {
    type Model = Ticket;

    fn table(table: Table<Ticket>) -> Table<Ticket> {
        table.column(Ticket::title).column(Ticket::team)
    }

    fn form(form: Form<Ticket>) -> Form<Ticket> {
        form.edit_in(Place::Modal)
            .field(Ticket::title)
            .field(Ticket::team)
            .creatable(true)
    }

    fn view(view: RecordView<Ticket>) -> RecordView<Ticket> {
        view.open_in(Place::Modal)
    }

    fn actions(actions: Actions<Ticket>) -> Actions<Ticket> {
        actions.row(
            Action::new("Close")
                .on_record()
                .run(async |_: RecordContext<User, Ticket>| Ok(Done::notice("Closed"))),
        )
    }
}

/// The tables; team 1 with tickets 1 and 2, team 2 with ticket 3.
async fn desk(connection: ConnectionConfig) -> laravel::Result<(Application, User)> {
    let (app, admin, _) = app(connection).await?;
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
                .await
        })
        .await?;
        create!(Team { name: "Support" }).await?;
        create!(Team { name: "Sales" }).await?;
        for (team_id, title) in [(1, "Printer"), (1, "Mouse"), (2, "Quote")] {
            create!(Ticket { team_id, title }).await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    Ok((app, admin))
}

/// Every `id="…"` of a page that appears more than once.
fn repeated_ids(page: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut repeated = Vec::new();
    for part in page.split(" id=\"").skip(1) {
        let id = part.split('"').next().unwrap_or_default().to_owned();
        if !seen.insert(id.clone()) {
            repeated.push(id);
        }
    }
    repeated
}

/// Every `form="…"` a button of the page names.
fn named_forms(page: &str) -> Vec<String> {
    page.split(" form=\"")
        .skip(1)
        .map(|part| part.split('"').next().unwrap_or_default().to_owned())
        .collect()
}

/// The `<form>` of the page with the id `id`, whole.
fn form_by_id<'a>(page: &'a str, id: &str) -> &'a str {
    let at = page
        .find(&format!(" id=\"{id}\""))
        .unwrap_or_else(|| panic!("no #{id} in {page}"));
    let start = page[..at].rfind("<form").expect("the id is a form's");
    let end = at + page[at..].find("</form>").expect("the form ends");
    &page[start..end]
}

/// The address a form is sent to, and its hidden fields, without the CSRF token.
fn form_fields(form: &str) -> (String, Vec<(String, String)>) {
    let attribute = |tag: &str, name: &str| -> String {
        tag.split(&format!(" {name}=\""))
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap_or_default()
            .replace("&amp;", "&")
    };
    let action = attribute(form, "action");
    let fields = form
        .split("<input ")
        .skip(1)
        .map(|tag| (attribute(tag, "name"), attribute(tag, "value")))
        .filter(|(name, _)| name != "_token")
        .collect();
    (action, fields)
}

/// The record's page and its form's page, each with a ticket's dialog over it, as the script
/// puts it in the page's overlay: the dialog's buttons send the dialog's forms.
async fn a_dialog_over_a_record_page_sends_its_own_forms(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = desk(connection).await?;
    for page_url in ["/admin/teams/1", "/admin/teams/1/edit"] {
        let page = app.get(page_url).acting_as(&admin).await;
        page.assert_ok();
        let page = page.text();
        // The page's own delete sends the team.
        assert!(
            form_by_id(&page, "nv-delete-record").contains("name=\"records[]\" value=\"1\""),
            "{page}"
        );
        assert!(
            form_by_id(&page, "nv-record-actions").contains("action=\"/admin/teams\""),
            "{page}"
        );
        for dialog_url in ["/admin/tickets/2", "/admin/tickets/2/edit"] {
            let dialog = app
                .get(dialog_url)
                .acting_as(&admin)
                .header("HX-Request", "true")
                .header("HX-Target", "nv-overlay")
                .header("HX-Current-URL", format!("http://localhost{page_url}"))
                .await;
            dialog.assert_ok();
            let dialog = dialog.text();
            assert!(dialog.contains("<dialog"), "{dialog_url}: {dialog}");
            let both = format!("{page}{dialog}");
            assert_eq!(repeated_ids(&both), Vec::<String>::new(), "{page_url} + {dialog_url}");
            // Each form a button of the dialog sends is in the dialog.
            let named = named_forms(&dialog);
            assert!(named.contains(&"nv-dialog-delete-record".to_owned()), "{named:?}");
            assert!(named.contains(&"nv-dialog-record-actions".to_owned()), "{named:?}");
            for id in &named {
                assert!(
                    dialog.contains(&format!(" id=\"{id}\"")),
                    "{dialog_url}: #{id} isn't in the dialog"
                );
            }
            let actions = form_by_id(&dialog, "nv-dialog-record-actions");
            assert!(actions.contains("action=\"/admin/tickets\""), "{actions}");
            // Its delete names the ticket, and sending it deletes the ticket, not the team.
            let delete = form_by_id(&dialog, "nv-dialog-delete-record");
            assert!(delete.contains("name=\"records[]\" value=\"2\""), "{delete}");
        }
    }
    let dialog = app
        .get("/admin/tickets/2")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .header("HX-Current-URL", "http://localhost/admin/teams/1")
        .await
        .text();
    let (action, mut fields) = form_fields(form_by_id(&dialog, "nv-dialog-delete-record"));
    assert!(action.starts_with("/admin/tickets/actions/delete"), "{action}");
    fields.push(("_confirmed".to_owned(), "1".to_owned()));
    app.post(&action).acting_as(&admin).form(fields).await.assert_redirect();
    app.assert_database_missing("tickets", serde_json::json!({ "id": 2 }))
        .await;
    app.assert_database_has("teams", serde_json::json!({ "id": 1 })).await;
    app.assert_database_has("tickets", serde_json::json!({ "id": 1 })).await;
    Ok(())
}

/// The form that creates a team for the ticket form's picker opens over that form, itself maybe
/// in a dialog: its field's action sends and replaces the picker's form, not the one under it.
async fn a_pickers_form_keeps_its_field_actions(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = desk(connection).await?;
    let pick = app
        .get("/admin/teams/create?pick_for=%2Fadmin%2Ftickets%2F1%2Fedit&pick_field=team_id")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay-pick")
        .await;
    pick.assert_ok()
        .assert_see("id=\"nv-pick-form\"")
        .assert_see("hx-target=\"#nv-pick-form\" hx-select=\"#nv-pick-form\"")
        .assert_dont_see("#nv-dialog-form")
        // Its window looks as its own form says, not as the one under it.
        .assert_see("id=\"nv-pick-dialog-description\">Who answers the tickets.</p>");
    let under = app
        .get("/admin/tickets/1/edit")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .await;
    under.assert_ok().assert_dont_see("Who answers the tickets.");
    assert_eq!(
        repeated_ids(&format!("{}{}", under.text(), pick.text())),
        Vec::<String>::new()
    );
    // In a dialog of its own, the form's action stays the dialog's.
    app.get("/admin/teams/1/edit")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-overlay")
        .await
        .assert_ok()
        .assert_see("hx-target=\"#nv-dialog-form\" hx-select=\"#nv-dialog-form\"");
    Ok(())
}

/// The tables, the record pages and the form pages repeat no id, and every form a button names
/// is on the page.
async fn no_page_repeats_an_id(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = desk(connection).await?;
    for url in [
        "/admin/teams",
        "/admin/teams/1",
        "/admin/teams/1/edit",
        "/admin/teams/create",
        "/admin/tickets",
        "/admin/tickets/1",
        "/admin/tickets/1/edit",
    ] {
        let page = app.get(url).acting_as(&admin).await;
        page.assert_ok();
        let page = page.text();
        assert_eq!(repeated_ids(&page), Vec::<String>::new(), "{url}");
        for id in named_forms(&page) {
            assert!(
                page.contains(&format!(" id=\"{id}\"")),
                "{url}: #{id} isn't on the page"
            );
        }
    }
    Ok(())
}

on_each_database! {
    a_dialog_over_a_record_page_sends_its_own_forms => "dialog_forms_own",
    a_pickers_form_keeps_its_field_actions => "dialog_forms_pick",
    no_page_repeats_an_id => "dialog_forms_ids",
}

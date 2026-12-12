//! A resource's query decides which records a user sees at all: in the table, its count, search
//! and download, the forms, and every action. A record outside it is as if it weren't there.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use navis::{Action, Actions, Done, Filled, Form, RecordContext, Resource, Table, Values};
use support::{User, app, on_each_database};

#[model]
pub struct Ticket {
    pub id: i64,
    pub subject: String,
    pub owner_id: i64,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[laravel::input(fills = Ticket)]
#[validate(anyone)]
pub struct StoreTicket {
    #[validate(required)]
    pub subject: String,
}

pub struct Tickets;

#[navis::resource(input = StoreTicket)]
impl Resource for Tickets {
    type Model = Ticket;

    /// Admins see every ticket; anyone else only their own.
    fn query(query: Builder<Ticket>, user: &User) -> Builder<Ticket> {
        if user.is_admin {
            query
        } else {
            query.filter(Ticket::owner_id.eq(user.id))
        }
    }

    fn table(table: Table<Ticket>) -> Table<Ticket> {
        table.column(Ticket::subject).searchable().sortable().export_csv()
    }

    fn form(form: Form<Ticket>) -> Form<Ticket> {
        form.field(Ticket::subject).suffix_action(Action::new("Shout").run_form(
            async |ticket: Option<Ticket>, _: Values<Ticket>| {
                let subject = ticket.map(|ticket| ticket.subject.to_uppercase()).unwrap_or_default();
                Ok(Filled::set(Ticket::subject, subject))
            },
        ))
    }

    fn actions(actions: Actions<Ticket>) -> Actions<Ticket> {
        actions
            .row(Action::new("Close").run(async |cx: RecordContext<User, Ticket>| {
                let mut ticket = cx.into_record();
                let subject = format!("{} (closed)", ticket.subject);
                ticket.update().subject(subject).await?;
                Ok(Done::notice("Closed"))
            }))
            .bulk(Action::new("Close all").run_many(async |tickets: Vec<Ticket>| {
                for mut ticket in tickets {
                    let subject = format!("{} (closed)", ticket.subject);
                    ticket.update().subject(subject).await?;
                }
                Ok(Done::notice("Closed"))
            }))
    }
}

/// Two clerks' tickets and the admin.
async fn helpdesk(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("tickets", |table| {
                        table.id();
                        table.string("subject");
                        table.big_integer("owner_id");
                        table.timestamps();
                    })
                    .await
            })
            .await?;
            let clerk = create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await?;
            let other = create!(User {
                name: "Other clerk",
                email: "other@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await?;
            for (subject, owner) in [("Mine one", clerk.id), ("Theirs", other.id), ("Mine two", clerk.id)] {
                create!(Ticket {
                    subject: subject,
                    owner_id: owner
                })
                .await?;
            }
            Ok::<_, laravel::Error>(clerk)
        })
        .await?;
    Ok((app, admin, clerk))
}

async fn a_user_sees_only_what_the_query_gives_them(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = helpdesk(connection).await?;
    // The table, its count, its search.
    app.get("/admin/tickets")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_see("Mine one")
        .assert_see("Mine two")
        .assert_dont_see("Theirs")
        .assert_see("Showing 1 to 2 of 2 results");
    app.get("/admin/tickets?search=Theirs")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_dont_see("<td");
    app.get("/admin/tickets")
        .acting_as(&admin)
        .await
        .assert_see("Theirs")
        .assert_see("Showing 1 to 3 of 3 results");
    // The download.
    let csv = app.get("/admin/tickets/export").acting_as(&clerk).await.text();
    assert!(csv.contains("Mine one") && csv.contains("Mine two"), "{csv}");
    assert!(!csv.contains("Theirs"), "{csv}");
    Ok(())
}

async fn a_guessed_key_is_as_if_it_werent_there(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, clerk) = helpdesk(connection).await?;
    // Ticket 2 is the other clerk's.
    app.get("/admin/tickets/2/edit")
        .acting_as(&clerk)
        .await
        .assert_not_found();
    app.post("/admin/tickets/2")
        .acting_as(&clerk)
        .form([("subject", "Taken")])
        .await
        .assert_not_found();
    app.post("/admin/tickets/actions/close")
        .acting_as(&clerk)
        .form([("records[]", "2")])
        .await
        .assert_not_found();
    app.post("/admin/tickets/actions/delete")
        .acting_as(&clerk)
        .form([("records[]", "2"), ("_confirmed", "1")])
        .await
        .assert_not_found();
    app.post("/admin/tickets/2/fields/subject/shout")
        .acting_as(&clerk)
        .header("HX-Request", "true")
        .form([("subject", "x")])
        .await
        .assert_not_found();
    // Among the selected, theirs is counted as gone and left alone.
    let done = app
        .post("/admin/tickets/bulk/close-all")
        .acting_as(&clerk)
        .form([("records[]", "1"), ("records[]", "2")])
        .await;
    done.assert_redirect_to("/admin/tickets");
    app.get("/admin/tickets")
        .acting_as(&clerk)
        .with_cookies_from(&done)
        .await
        .assert_see("One selected record is gone");
    app.assert_database_has(
        "tickets",
        serde_json::json!({ "id": 1, "subject": "Mine one (closed)" }),
    )
    .await;
    app.assert_database_has("tickets", serde_json::json!({ "id": 2, "subject": "Theirs" }))
        .await;
    // Their own works as before.
    app.get("/admin/tickets/1/edit").acting_as(&clerk).await.assert_ok();
    app.post("/admin/tickets/3")
        .acting_as(&clerk)
        .form([("subject", "Mine, saved")])
        .await
        .assert_redirect_to("/admin/tickets");
    Ok(())
}

on_each_database! {
    a_user_sees_only_what_the_query_gives_them => "navis_scope_1",
    a_guessed_key_is_as_if_it_werent_there => "navis_scope_2",
}

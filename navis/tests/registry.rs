//! Resources as the panel holds them: in the menu or out of it, and a resource's scope applied to
//! any query of its model, such as another record's relation.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{HasMany, create, model};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use navis::__private::Queries;
use navis::Resource;
use support::{User, app_routed, on_each_database};

#[model]
pub struct Desk {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub tickets: HasMany<Ticket>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[model]
pub struct Ticket {
    pub id: i64,
    pub desk_id: i64,
    pub subject: String,
    pub owner_id: i64,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// Reached through the tickets, not from the menu.
pub struct Desks;

#[navis::resource]
impl Resource for Desks {
    type Model = Desk;
    const IN_MENU: bool = false;
}

pub struct Tickets;

#[navis::resource]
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
}

/// The application's own page: the subjects of a desk's tickets the user sees, through the
/// tickets' resource.
async fn desk_tickets(Params(desk): Params<i64>, request: Request) -> laravel::Result<String> {
    let desk = Desk::find(desk).await?.ok_or_else(|| laravel::abort(404))?;
    let tickets = Tickets::scoped_from(&request, desk.tickets()).await?.get().await?;
    let subjects: Vec<String> = tickets.into_iter().map(|ticket| ticket.subject).collect();
    Ok(subjects.join(","))
}

/// Two desks, each with tickets of the clerk and of the admin.
async fn helpdesk(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app_routed(
        connection,
        |panel| panel,
        |route| {
            route.get("/desks/{desk}/tickets", desk_tickets);
        },
    )
    .await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("desks", |table| {
                        table.id();
                        table.string("name");
                        table.timestamps();
                    })
                    .await?;
                tx.schema()
                    .create("tickets", |table| {
                        table.id();
                        table.big_integer("desk_id");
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
            let front = create!(Desk { name: "Front" }).await?;
            let back = create!(Desk { name: "Back" }).await?;
            for (desk, subject, owner) in [
                (front.id, "Front, mine", clerk.id),
                (front.id, "Front, the admin's", admin.id),
                (back.id, "Back, mine", clerk.id),
            ] {
                create!(Ticket {
                    desk_id: desk,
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

async fn a_resource_out_of_the_menu_still_opens(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = helpdesk(connection).await?;
    let page = app.get("/admin/tickets").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("<a class=\"nv-nav-item\" href=\"/admin/tickets\"")
        .assert_dont_see("href=\"/admin/desks\"");
    app.get("/admin/desks")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Front")
        .assert_dont_see("<a class=\"nv-nav-item\" href=\"/admin/desks\"");
    Ok(())
}

async fn a_relation_keeps_the_related_resources_scope(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = helpdesk(connection).await?;
    // The relation narrows to the desk; the scope to the user's own tickets.
    app.get("/desks/1/tickets")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_see("Front, mine")
        .assert_dont_see("the admin's")
        .assert_dont_see("Back");
    app.get("/desks/1/tickets")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Front, mine")
        .assert_see("Front, the admin's")
        .assert_dont_see("Back");
    Ok(())
}

on_each_database! {
    a_resource_out_of_the_menu_still_opens => "navis_registry_1",
    a_relation_keeps_the_related_resources_scope => "navis_registry_2",
}

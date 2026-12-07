//! Two connections may each have a table of the same name; a record without a title of its own
//! is named by the unique column of its own table. A file of its own: the tables these models
//! read don't exist in the other tests' databases.
mod support;

use laravel::model::{create, model};
use laravel::testing::prelude::*;
use navis::Resource;
use support::{app_configured, sqlite};

/// A ticket, on the application's own database: its code is unique.
#[model]
pub struct Ticket {
    pub id: i64,
    pub code: String,
}

#[laravel::input(fills = Ticket)]
#[validate(anyone)]
pub struct StoreTicket {
    pub code: String,
}

pub struct Tickets;

#[navis::resource(input = StoreTicket)]
impl Resource for Tickets {
    type Model = Ticket;
}

/// A ticket in an archive, a table of the same name on another database: there the serial is
/// unique and the code is not.
#[model(connection = "archive", table = "tickets")]
pub struct ArchivedTicket {
    pub id: i64,
    pub code: String,
    pub serial: String,
}

#[laravel::input(fills = ArchivedTicket)]
#[validate(anyone)]
pub struct StoreArchivedTicket {
    pub code: String,
    pub serial: String,
}

pub struct ArchivedTickets;

#[navis::resource(input = StoreArchivedTicket)]
impl Resource for ArchivedTickets {
    type Model = ArchivedTicket;
}

/// Each table of the same name is described on its own connection.
#[tokio::test]
async fn tables_of_one_name_on_two_connections_name_their_records_apart() -> laravel::Result<()> {
    let (app, admin, _) = app_configured(
        sqlite(),
        |panel| panel,
        |_| {},
        |config| {
            config.database.add_connection("archive", sqlite());
        },
    )
    .await?;
    app.scope(async || {
        laravel::db::connection("app")?
            .schema()
            .create("tickets", |table| {
                table.id();
                table.string("code").unique();
            })
            .await?;
        laravel::db::connection("archive")?
            .schema()
            .create("tickets", |table| {
                table.id();
                table.string("code");
                table.string("serial").unique();
            })
            .await?;
        create!(Ticket { code: "T-1" }).await?;
        create!(ArchivedTicket {
            code: "OLD",
            serial: "S-77"
        })
        .await
    })
    .await?;
    let page = app.get("/admin/tickets/1/edit").acting_as(&admin).await;
    page.assert_ok().assert_see("Edit T-1");
    let page = app.get("/admin/archived-tickets/1/edit").acting_as(&admin).await;
    page.assert_ok().assert_see("Edit S-77");
    Ok(())
}

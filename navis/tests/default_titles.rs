//! A record whose resource gives no title and whose model has none of the columns that usually
//! name a record is named by the first column its table keeps unique, else by its key.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use navis::Resource;
use support::{app, on_each_database};

#[model]
pub struct Invoice {
    pub id: i64,
    pub total: i64,
    pub number: String,
}

#[laravel::input(fills = Invoice)]
#[validate(anyone)]
pub struct StoreInvoice {
    pub total: i64,
    pub number: String,
}

pub struct Invoices;

#[navis::resource(input = StoreInvoice)]
impl Resource for Invoices {
    type Model = Invoice;
}

/// A key to an API: unique, but never a title.
#[model]
pub struct Device {
    pub id: i64,
    pub api_token: String,
}

#[laravel::input(fills = Device)]
#[validate(anyone)]
pub struct StoreDevice {
    pub api_token: String,
}

pub struct Devices;

#[navis::resource(input = StoreDevice)]
impl Resource for Devices {
    type Model = Device;
}

async fn the_first_unique_column_names_a_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("invoices", |table| {
                    table.id();
                    table.integer("total");
                    table.string("number").unique();
                })
                .await?;
            tx.schema()
                .create("devices", |table| {
                    table.id();
                    table.string("api_token").unique();
                })
                .await
        })
        .await?;
        create!(Invoice {
            total: 120,
            number: "INV-0042"
        })
        .await?;
        create!(Device { api_token: "s3cr3t" }).await
    })
    .await?;
    let page = app.get("/admin/invoices/1/edit").acting_as(&admin).await;
    page.assert_ok().assert_see("Edit INV-0042");
    // The list's delete asks about the invoice by its number too.
    app.get("/admin/invoices")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("INV-0042");
    let page = app.get("/admin/devices/1/edit").acting_as(&admin).await;
    page.assert_ok().assert_see("Edit #1");
    Ok(())
}

on_each_database! {
    the_first_unique_column_names_a_record => "navis_default_titles_1",
}

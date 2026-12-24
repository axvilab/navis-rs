//! What a list says while it has no records, and what it offers there.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::prelude::*;
use navis::{Import, Resource, Table};
use support::{Order, Product, User, app_with, on_each_database};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct ProductInput {
    pub name: String,
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
}

pub struct Products;

#[navis::resource(input = ProductInput)]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .empty_state("Your <catalogue> is empty", "Import a price list.")
            .import_csv(Import::new())
            .column(Product::name)
            .searchable()
    }
}

/// Its records come from elsewhere, and its words are the panel's.
pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;
}

const OFFERS: &str = "nv-empty-state-actions";

async fn an_empty_list_says_what_to_do(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _): (_, User, _) = app_with(connection, |panel| panel).await?;
    let list = async |address: &str| {
        let page = app.get(address).acting_as(&admin).await;
        page.assert_ok().text().to_string()
    };
    let empty = list("/admin/products").await;
    assert!(empty.contains("Your &lt;catalogue&gt; is empty") && empty.contains("Import a price list."));
    let (_, offers) = empty.split_once(OFFERS).expect("what it offers");
    let offers = offers.split("</div>").next().unwrap_or_default();
    assert!(
        offers.contains("/admin/products/create") && offers.contains("/admin/products/_import"),
        "{offers}"
    );

    // What a search doesn't find isn't the first record's place.
    let nothing = list("/admin/products?search=Rope").await;
    assert!(!nothing.contains("catalogue") && !nothing.contains("/_import\" class=\"nv-btn nv-btn-sm"));

    let orders = list("/admin/orders").await;
    assert!(orders.contains("No orders yet") && !orders.contains(OFFERS), "{orders}");
    Ok(())
}

on_each_database! {
    an_empty_list_says_what_to_do => "navis_empty_state",
}

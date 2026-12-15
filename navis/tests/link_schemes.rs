//! An address kept in a record may be anything its author typed: a link leads to a page, an email
//! or a phone number, and any other address leaves the value without one.
mod support;

use laravel::model::create;
use laravel::testing::prelude::*;
use navis::block::{Button, Card, Detail, Stat, Text};
use navis::{Notice, Page, RecordContext, RecordView, Resource, Table};
use support::{Product, User, app, sqlite};

/// Products whose notes hold the address of their maker.
pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .link(|product: &Product| product.notes.clone())
            .row_link(|product: &Product| product.notes.clone())
    }

    fn view(view: RecordView<Product>) -> RecordView<Product> {
        view.detail(Product::sku)
            .link(|product: &Product| product.notes.clone())
    }
}

/// A page of a product, every block on it a link to the maker.
#[navis::page(resource = Products, slug = "maker", label = "Maker")]
async fn maker(cx: RecordContext<User, Product>) -> navis::Result<Page> {
    let url = cx.record().notes.clone().unwrap_or_default();
    Notice::new("Maker").link("Visit", url.clone()).send();
    Ok(Page::new("Maker")
        .add(Button::link("Open", url.clone()))
        .add(Card::new().link(url.clone()).add(Text::new("In a card")))
        .add(Stat::new("Visits", "5").link(url.clone()))
        .add(Detail::new("Site", "theirs").link(url)))
}

#[tokio::test]
async fn a_link_never_runs_what_a_record_holds() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    app.scope(async || {
        for (sku, notes) in [("A", "https://maker.example"), ("B", "javascript:alert(1)")] {
            create!(Product {
                name: "Rope",
                sku: sku,
                price_cents: 100,
                status: "active",
                notes: Some(notes.to_owned()),
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    for page in ["/admin/products/1", "/admin/products/1/maker"] {
        app.get(page)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see("href=\"https://maker.example\"");
    }
    for page in ["/admin/products", "/admin/products/2", "/admin/products/2/maker"] {
        app.get(page)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_dont_see("javascript:");
    }
    Ok(())
}

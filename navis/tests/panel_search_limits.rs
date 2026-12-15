//! What the search over the whole panel costs: a query for each resource, no more with many
//! records than with few, a cap on the records shown, and a limit on one user's requests. At a
//! path of its own.

mod support;

use laravel::testing::prelude::*;
use navis::block::Badge;
use navis::{PageContext, Panel, Resource, Table};
use support::{Product, QueryLog, User, app_with, assert_queries, products, sqlite};

macro_rules! shelves {
    ($($shelf:ident,)*) => {
        $(
            pub struct $shelf;

            #[navis::resource]
            impl Resource for $shelf {
                type Model = Product;

                fn table(table: Table<Product>) -> Table<Product> {
                    table.column(Product::name).searchable()
                }

                async fn badge(_cx: PageContext<User>) -> navis::Result<Option<Badge>> {
                    Ok(Some(Badge::new(Product::query().count().await?)))
                }
            }
        )*
    };
}

shelves! {
    ShelfA,
    ShelfB,
    ShelfC,
    ShelfD,
    ShelfE,
    ShelfF,
    ShelfG,
}

/// Its table searches nothing.
pub struct Quiet;

#[navis::resource]
impl Resource for Quiet {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table.column(Product::name)
    }
}

fn office(panel: Panel<User>) -> Panel<User> {
    panel.path("/office")
}

#[tokio::test]
async fn a_search_runs_one_query_for_each_resource() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), office).await?;
    let log = QueryLog::listen(&app).await;
    let find = |term: &'static str| {
        app.get(format!("/office/_search?_part=list&q={term}"))
            .acting_as(&admin)
    };
    products(&app, 1).await?;
    // The first look at the tables, once per application.
    find("product").await.assert_ok();

    let (page, few) = log.count(find("product")).await;
    page.assert_ok().assert_see("data-said=\"7 results\"");
    products_more(&app).await?;
    let (page, many) = log.count(find("more")).await;
    page.assert_ok().assert_see("data-said=\"25 results\"");
    // The first five give the twenty-five records shown; the other two aren't asked.
    assert_eq!(few.len(), many.len() + 2, "{few:#?}\n{many:#?}");
    let (_, again) = log.count(find("more")).await;
    // The user and the five.
    assert_queries("the search", &many, &again, 6);
    Ok(())
}

/// Thirty products besides those of [`products`].
async fn products_more(app: &Application) -> laravel::Result<()> {
    app.scope(async || {
        for number in 1..=30 {
            laravel::model::create!(Product {
                name: format!("More {number:02}"),
                sku: format!("MORE-{number:03}"),
                price_cents: 100,
                status: "active",
            })
            .await?;
        }
        Ok(())
    })
    .await
}

#[tokio::test]
async fn past_the_cap_the_page_links_to_the_other_tables() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), office).await?;
    products_more(&app).await?;
    let page = app.get("/office/_search?q=more").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("25 results")
        .assert_see("href=\"/office/shelf-a?search=more\"")
        .assert_see("There are more places to look.")
        .assert_see("href=\"/office/shelf-f?search=more\"")
        .assert_see("href=\"/office/shelf-g?search=more\"")
        .assert_dont_see("href=\"/office/quiet?search=more\"");
    assert_eq!(page.text().matches("nv-find-result\"").count(), 25);
    Ok(())
}

#[tokio::test]
async fn one_user_asks_so_often_a_minute() -> laravel::Result<()> {
    let (app, admin, customer) = app_with(sqlite(), office).await?;
    for _ in 0..120 {
        app.get("/office/_search?_part=list&q=a")
            .acting_as(&admin)
            .await
            .assert_ok();
    }
    app.get("/office/_search?q=rope")
        .acting_as(&admin)
        .await
        .assert_status(429);
    // Another user's count is their own.
    app.get("/office/_search?q=rope")
        .acting_as(&customer)
        .await
        .assert_status(403);
    Ok(())
}

#[tokio::test]
async fn a_panel_may_go_without_it() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| office(panel).without_search()).await?;
    app.get("/office/shelf-a")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("_search")
        .assert_dont_see("nv-find");
    app.get("/office/_search?q=rope")
        .acting_as(&admin)
        .await
        .assert_status(404);
    Ok(())
}

//! How many queries the panel's pages run: as many with fifty rows as with three, so nothing is
//! read row by row, and no more than each page's budget.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::create;
use laravel::testing::prelude::*;
use navis::{Action, Actions, Done, RecordContext, Resource, Table};
use support::{Product, QueryLog, User, app, assert_queries, on_each_database, products};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
    pub in_stock: bool,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .searchable()
            .sortable()
            .column(Product::price_cents)
            .sortable()
            .column(Product::status)
            .badge()
            .column(Product::in_stock)
            .filter(Product::status)
            .export_csv()
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            // Offered on the record's form and page too, which read the record once for both.
            .row(
                Action::new("Raise the price")
                    .on_record(true)
                    .run(async |cx: RecordContext<User, Product>| {
                        let mut product = cx.record().clone();
                        let price = product.price_cents + 100;
                        product.update().price_cents(price).await?;
                        Ok(Done::notice("Raised"))
                    }),
            )
            .bulk(
                Action::new("Raise all prices").run_many(async |products: Vec<Product>| {
                    let ids: Vec<i64> = products.iter().map(|product| product.id).collect();
                    Product::query()
                        .filter(Product::id.is_in(ids))
                        .update()
                        .price_cents(9_999)
                        .await?;
                    Ok(Done::notice("Raised"))
                }),
            )
    }
}

/// The same products under a policy that asks the database each time, with several actions
/// that ask it the same questions about each row.
pub struct Guarded;

#[navis::resource(input = StoreProduct, policy = GuardedPolicy)]
impl Resource for Guarded {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("guarded");

    fn table(table: Table<Product>) -> Table<Product> {
        table.column(Product::name)
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(
                Action::new("Raise")
                    .on_record(true)
                    .run(async |_: RecordContext<User, Product>| Ok(Done::notice("Raised"))),
            )
            .row(
                Action::new("Lower")
                    .on_record(true)
                    .run(async |_: RecordContext<User, Product>| Ok(Done::notice("Lowered"))),
            )
            .row(
                Action::new("Ship")
                    .policy(GuardedPolicy::ship)
                    .on_record(true)
                    .run(async |_: RecordContext<User, Product>| Ok(Done::notice("Shipped"))),
            )
            .bulk(Action::new("Raise all").run_many(async |_products: Vec<Product>| Ok(Done::notice("Raised"))))
    }
}

/// Each answer about a record costs a query, as a policy that looks at the user's team would.
pub struct GuardedPolicy;

#[laravel::auth::policy]
impl GuardedPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub async fn view(_user: &User, product: &Product) -> laravel::Result<bool> {
        still_there(product).await
    }
    pub async fn update(_user: &User, product: &Product) -> laravel::Result<bool> {
        still_there(product).await
    }
    pub async fn delete(_user: &User, product: &Product) -> laravel::Result<bool> {
        still_there(product).await
    }
    pub async fn ship(_user: &User, product: &Product) -> laravel::Result<bool> {
        still_there(product).await
    }
}

/// One query.
async fn still_there(product: &Product) -> laravel::Result<bool> {
    Ok(Product::query().filter(Product::id.eq(product.id)).count().await? > 0)
}

/// The panel's first look at the table, once per application: what its first row says about
/// the columns, which no later request asks again.
async fn warm_up(app: &Application, admin: &User) {
    app.get("/admin/products").acting_as(admin).await.assert_ok();
}

/// Products numbered `from` to `to`, after those [`products`] adds.
async fn more_products(app: &Application, from: i64, to: i64) -> laravel::Result<()> {
    app.scope(async || {
        for number in from..=to {
            create!(Product {
                name: format!("Product {number:02}"),
                sku: format!("SKU-{number:03}"),
                price_cents: number * 1000 + 99,
                status: "active",
            })
            .await?;
        }
        Ok(())
    })
    .await
}

/// The queries of each page, by its name, and how many rows the list showed.
async fn pages(app: &Application, admin: &User, log: &QueryLog) -> (Vec<(&'static str, Vec<String>)>, usize) {
    let keys: Vec<(&str, String)> = app
        .scope(async || Product::query().get().await)
        .await
        .expect("the products")
        .iter()
        .map(|product| ("records[]", product.id.to_string()))
        .collect();
    let mut counted = Vec::new();

    let (page, queries) = log
        .count(
            app.get("/admin/products?search=product&sort=-price_cents&status=active&page=1")
                .acting_as(admin),
        )
        .await;
    page.assert_ok();
    let rows = page.text().matches("<tr data-key=").count();
    counted.push(("the list", queries));

    let (page, queries) = log.count(app.get("/admin/products/1/edit").acting_as(admin)).await;
    page.assert_ok().assert_see("/admin/products/actions/raise-the-price");
    counted.push(("the edit page", queries));

    let (page, queries) = log
        .count(
            app.get("/admin/products/1/edit")
                .acting_as(admin)
                .header("HX-Request", "true")
                .header("HX-Target", "nv-overlay"),
        )
        .await;
    page.assert_ok();
    counted.push(("the edit form in a dialog", queries));

    let (page, queries) = log.count(app.get("/admin/products/1").acting_as(admin)).await;
    page.assert_ok().assert_see("/admin/products/actions/raise-the-price");
    counted.push(("the record's page", queries));

    let (page, queries) = log
        .count(app.get("/admin/products/1").acting_as(admin).header(
            "Referer",
            "http://localhost/admin/products?search=product&sort=-price_cents",
        ))
        .await;
    page.assert_ok();
    counted.push(("the record's page opened from the table", queries));

    let (page, queries) = log
        .count(
            app.get("/admin/products/1")
                .acting_as(admin)
                .header("HX-Request", "true")
                .header("HX-Target", "nv-overlay"),
        )
        .await;
    page.assert_ok();
    counted.push(("the record in a dialog", queries));

    let (page, queries) = log.count(app.get("/admin/products/create").acting_as(admin)).await;
    page.assert_ok();
    counted.push(("the create page", queries));

    let (done, queries) = log
        .count(
            app.post("/admin/products/actions/raise-the-price")
                .acting_as(admin)
                .form([("records[]", "1")]),
        )
        .await;
    done.assert_redirect();
    counted.push(("a row action", queries));

    let (done, queries) = log
        .count(
            app.post("/admin/products/bulk/raise-all-prices")
                .acting_as(admin)
                .form(keys),
        )
        .await;
    done.assert_redirect();
    counted.push(("a bulk action on every row", queries));

    let (download, queries) = log.count(app.get("/admin/products/export").acting_as(admin)).await;
    download.assert_ok();
    counted.push(("the CSV file", queries));

    let (page, queries) = log.count(app.get("/admin").acting_as(admin)).await;
    page.assert_ok();
    counted.push(("the dashboard", queries));
    (counted, rows)
}

/// Each page's budget of queries.
const BUDGETS: [(&str, usize); 11] = [
    // The count, then the page.
    ("the list", 2),
    // The record.
    ("the edit page", 1),
    ("the edit form in a dialog", 1),
    ("the record's page", 1),
    // The record, then the records on either side of it in the table.
    ("the record's page opened from the table", 2),
    ("the record in a dialog", 1),
    ("the create page", 0),
    // The record, then the action's own update.
    ("a row action", 2),
    // The records in one query, then the action's own update.
    ("a bulk action on every row", 2),
    // One chunk of rows.
    ("the CSV file", 1),
    // One count for each resource, and this panel has two.
    ("the dashboard", 2),
];

async fn no_page_reads_row_by_row(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let log = QueryLog::listen(&app).await;
    products(&app, 3).await?;
    warm_up(&app, &admin).await;
    let (few, few_rows) = pages(&app, &admin, &log).await;
    more_products(&app, 4, 50).await?;
    let (many, many_rows) = pages(&app, &admin, &log).await;
    assert_eq!((few_rows, many_rows), (2, 25), "the list shows a page of the rows");
    for ((page, few), (_, many)) in few.iter().zip(&many) {
        let budget = BUDGETS
            .iter()
            .find(|(name, _)| name == page)
            .map_or(0, |(_, budget)| *budget);
        assert_queries(page, few, many, budget);
    }
    Ok(())
}

/// The file is read a chunk at a time: one query more for each chunk after the first.
async fn the_file_costs_one_query_a_chunk(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let log = QueryLog::listen(&app).await;
    products(&app, 3).await?;
    warm_up(&app, &admin).await;
    let (_, few) = log.count(app.get("/admin/products/export").acting_as(&admin)).await;
    more_products(&app, 4, 1201).await?;
    let (download, many) = log.count(app.get("/admin/products/export").acting_as(&admin)).await;
    download.assert_ok();
    assert_eq!(few.len(), 1, "three rows are one chunk:\n{}", few.join("\n"));
    assert_eq!(many.len(), 3, "1201 rows are three chunks of 500:\n{}", many.join("\n"));
    Ok(())
}

/// The policy is asked each of its questions once about each record, however many actions ask
/// it the same: a row costs one query for each policy method, not one for each action.
async fn the_policy_answers_once_per_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let log = QueryLog::listen(&app).await;
    products(&app, 3).await?;
    app.get("/admin/guarded").acting_as(&admin).await.assert_ok();
    let (_, few) = log.count(app.get("/admin/guarded").acting_as(&admin)).await;
    let (_, page) = log.count(app.get("/admin/guarded/1").acting_as(&admin)).await;
    more_products(&app, 4, 50).await?;
    let (list, many) = log.count(app.get("/admin/guarded").acting_as(&admin)).await;
    assert_eq!(list.text().matches("<tr data-key=").count(), 25);
    // View, update, delete and ship for each of the 22 rows more.
    assert_eq!(
        many.len() - few.len(),
        22 * 4,
        "three rows:\n{}\n\n25 rows:\n{}",
        few.join("\n"),
        many.join("\n")
    );
    // The record's page: the record, read again for its actions, and the four answers.
    assert!(page.len() <= 6, "the record's page:\n{}", page.join("\n"));
    Ok(())
}

on_each_database! {
    no_page_reads_row_by_row => "navis_queries_1",
    the_file_costs_one_query_a_chunk => "navis_queries_2",
    the_policy_answers_once_per_record => "navis_queries_3",
}

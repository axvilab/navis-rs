//! The panel reads each table's unique columns on its first request. One table it can't
//! describe doesn't make every request describe them all again.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::model;
use laravel::testing::prelude::*;
use navis::Resource;
use support::{Product, QueryLog, app, on_each_database};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
}

/// A model on a connection the application doesn't have: its table can't be described.
#[model(connection = "nowhere")]
pub struct Ghost {
    pub id: i64,
    pub code: String,
}

pub struct Ghosts;

#[navis::resource]
impl Resource for Ghosts {
    type Model = Ghost;
}

/// Whether `sql` reads a table's indexes, as each database asks.
fn reads_indexes(sql: &str) -> bool {
    let sql = sql.to_lowercase();
    sql.contains("index") || sql.contains("statistics")
}

/// The tables learned stay learned, and the one that failed is asked again only minutes later.
async fn a_table_that_cant_be_described_is_asked_again_only_later(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let log = QueryLog::listen(&app).await;
    let visit = async || {
        let (page, queries) = log.count(app.get("/admin/products").acting_as(&admin)).await;
        page.assert_ok();
        queries.into_iter().filter(|sql| reads_indexes(sql)).count()
    };
    assert!(visit().await > 0);
    for _ in 0..3 {
        assert_eq!(visit().await, 0);
    }
    // Minutes later the one that failed is asked again; still failing, it costs no query of
    // the others.
    app.travel(std::time::Duration::from_secs(10 * 60));
    assert_eq!(visit().await, 0);
    Ok(())
}

on_each_database! {
    a_table_that_cant_be_described_is_asked_again_only_later => "navis_title_learning_1",
}

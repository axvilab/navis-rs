mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::prelude::*;
use navis::{Icon, Resource, Table};
use support::{Product, app, on_each_database, products};

/// A table whose columns users may hide and move.
pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
    const ICON: Icon = Icon::Package;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .column(Product::sku)
            .toggleable()
            .group("Sale", |group| {
                group
                    .column(Product::price_cents)
                    .label("Price")
                    .column(Product::status)
                    .toggleable()
            })
            .column(Product::released_on)
            .label("Released")
            .hidden_by_default()
            .reorderable_columns()
    }
}

const COOKIE: &str = "navis_columns_products";

async fn the_table_starts_with_the_columns_it_shows_by_default(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-column-manager")
        .assert_see_in_order(&[
            "class=\"nv-group-row\"",
            "data-group=\"g:Sale\" data-members=\"price_cents status\" colspan=\"2\">Sale</th>",
            "<th scope=\"col\" data-col=\"name\"",
        ])
        .assert_see("data-col=\"released_on\" data-align=\"start\" data-user-hidden")
        .assert_dont_see("data-col=\"sku\" data-align=\"start\" data-user-hidden");
    Ok(())
}

async fn the_choice_is_kept_and_the_table_drawn_by_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    let choices = r#"{"visible":{"sku":false,"released_on":true},"order":["g:Sale","c:name"],"groups":{"g:Sale":["c:status","c:price_cents"]}}"#;
    let kept = app
        .post("/admin/products/columns")
        .acting_as(&admin)
        .form([("choices", choices)])
        .await;
    kept.assert_no_content();
    let cookie = kept.cookie(COOKIE).expect("the choice is kept in a cookie");

    app.get("/admin/products")
        .acting_as(&admin)
        .cookie(COOKIE, &cookie)
        .await
        .assert_ok()
        // The group first, its columns in the chosen order, then the rest in the table's.
        .assert_see_in_order(&[
            "<th scope=\"col\" data-col=\"status\"",
            "<th scope=\"col\" data-col=\"price_cents\"",
            "<th scope=\"col\" data-col=\"name\"",
            "<th scope=\"col\" data-col=\"sku\"",
            "<th scope=\"col\" data-col=\"released_on\"",
        ])
        .assert_see("data-col=\"sku\" data-align=\"start\" data-user-hidden")
        .assert_dont_see("data-col=\"released_on\" data-align=\"start\" data-user-hidden");
    Ok(())
}

async fn an_empty_choice_forgets_the_kept_one(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    app.post("/admin/products/columns")
        .acting_as(&admin)
        .form([("choices", "")])
        .await
        .assert_no_content()
        .assert_cookie_expired(COOKIE);
    Ok(())
}

async fn a_broken_choice_is_no_choice(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .cookie(COOKIE, "{not json")
        .await
        .assert_ok()
        .assert_see("data-col=\"released_on\" data-align=\"start\" data-user-hidden");
    Ok(())
}

async fn only_those_who_may_see_the_table_keep_a_choice(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, customer) = app(connection).await?;
    app.post("/admin/products/columns")
        .form([("choices", "{}")])
        .await
        .assert_redirect_to("/admin/login");
    let refused = app
        .post("/admin/products/columns")
        .acting_as(&customer)
        .form([("choices", "{}")])
        .await;
    assert!(refused.cookie(COOKIE).is_none());
    Ok(())
}

/// The column manager is a `<details>` holding a form: without the script, "Apply" sends the
/// columns ticked among those it may hide, and the table comes back drawn by them.
async fn the_manager_works_without_the_script(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<details class=\"nv-dd\" data-dropdown data-placement=\"bottom-end\" id=\"nv-columns-products\">")
        .assert_see("<form class=\"nv-columns\" method=\"post\" action=\"/admin/products/columns\"")
        .assert_see("name=\"shown[]\" id=\"nv-column-products-sku\" value=\"sku\" checked")
        .assert_see("<input type=\"hidden\" name=\"offered[]\" value=\"sku\">");

    let kept = app
        .post("/admin/products/columns")
        .acting_as(&admin)
        .from("/admin/products")
        .form([
            ("offered[]", "sku"),
            ("offered[]", "status"),
            ("offered[]", "released_on"),
            ("shown[]", "released_on"),
        ])
        .await;
    kept.assert_redirect_to("/admin/products");
    let cookie = kept.cookie(COOKIE).expect("the choice is kept in a cookie");
    app.get("/admin/products")
        .acting_as(&admin)
        .cookie(COOKIE, &cookie)
        .await
        .assert_ok()
        .assert_see("data-col=\"sku\" data-align=\"start\" data-user-hidden")
        .assert_see("data-col=\"status\" data-align=\"start\" data-user-hidden")
        .assert_dont_see("data-col=\"released_on\" data-align=\"start\" data-user-hidden");
    Ok(())
}

on_each_database! {
    the_table_starts_with_the_columns_it_shows_by_default => "navis_columns_1",
    the_choice_is_kept_and_the_table_drawn_by_it => "navis_columns_2",
    an_empty_choice_forgets_the_kept_one => "navis_columns_3",
    a_broken_choice_is_no_choice => "navis_columns_4",
    only_those_who_may_see_the_table_keep_a_choice => "navis_columns_5",
    the_manager_works_without_the_script => "navis_columns_6",
}

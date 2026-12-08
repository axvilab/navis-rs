mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::prelude::*;
use navis::{Columns, Icon, Resource, Table};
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

/// The same table, its column manager laid out in two columns.
pub struct Wide;

#[navis::resource]
impl Resource for Wide {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("wide");

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .column(Product::sku)
            .toggleable()
            .column_manager_columns(Columns::Two)
    }
}

const COOKIE: &str = "navis_columns_products";

async fn the_manager_is_one_column_unless_the_table_asks_for_more(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 2).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("--nv-dd-width: 17rem")
        .assert_see("--nv-columns-count: 1\"")
        .assert_dont_see("--nv-columns-count: 2");
    app.get("/admin/wide")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("--nv-dd-width: 30rem")
        .assert_see("--nv-columns-count: 2\"");
    Ok(())
}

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
            "data-group=\"g:Sale\" data-members=\"price_cents status\" colspan=\"2\"><span class=\"nv-group-label\">Sale</span></th>",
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
        .post("/admin/columns/products")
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
    app.post("/admin/columns/products")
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
    app.post("/admin/columns/products")
        .form([("choices", "{}")])
        .await
        .assert_redirect_to("/admin/login");
    let refused = app
        .post("/admin/columns/products")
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
        .assert_see("<form class=\"nv-columns\" method=\"post\" action=\"/admin/columns/products\"")
        .assert_see("name=\"shown[]\" id=\"nv-column-products-sku\" value=\"sku\" checked")
        .assert_see("<input type=\"hidden\" name=\"offered[]\" value=\"sku\">");

    let kept = app
        .post("/admin/columns/products")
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

/// Without the script a group's box hides or shows its columns as one, when it changed.
async fn a_group_box_works_without_the_script(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("name=\"groups[]\" id=\"nv-column-products-group-0\" value=\"g:Sale\" checked")
        .assert_see("<input type=\"hidden\" name=\"offered_groups[]\" value=\"g:Sale\">");

    // The group's box unticked: its column that may be hidden goes, though its own box is ticked.
    let kept = app
        .post("/admin/columns/products")
        .acting_as(&admin)
        .from("/admin/products")
        .form([
            ("offered[]", "sku"),
            ("offered[]", "status"),
            ("offered[]", "released_on"),
            ("shown[]", "sku"),
            ("shown[]", "status"),
            ("offered_groups[]", "g:Sale"),
        ])
        .await;
    kept.assert_redirect_to("/admin/products");
    let cookie = kept.cookie(COOKIE).expect("the choice is kept in a cookie");
    app.get("/admin/products")
        .acting_as(&admin)
        .cookie(COOKIE, &cookie)
        .await
        .assert_ok()
        .assert_see("data-col=\"status\" data-align=\"start\" data-user-hidden")
        .assert_dont_see("data-col=\"sku\" data-align=\"start\" data-user-hidden");

    // Its fixed column keeps the group's box ticked; a box left as it was leaves its columns
    // to their own boxes.
    let kept = app
        .post("/admin/columns/products")
        .acting_as(&admin)
        .from("/admin/products")
        .cookie(COOKIE, &cookie)
        .form([
            ("offered[]", "sku"),
            ("offered[]", "status"),
            ("offered[]", "released_on"),
            ("shown[]", "sku"),
            ("shown[]", "status"),
            ("offered_groups[]", "g:Sale"),
            ("groups[]", "g:Sale"),
        ])
        .await;
    let cookie = kept.cookie(COOKIE).expect("the choice is kept in a cookie");
    app.get("/admin/products")
        .acting_as(&admin)
        .cookie(COOKIE, &cookie)
        .await
        .assert_ok()
        .assert_dont_see("data-col=\"status\" data-align=\"start\" data-user-hidden");
    Ok(())
}

/// Without the script the arrows send the form too: the entry takes its neighbour's place, among
/// the entries outside groups or within its group.
async fn entries_move_without_the_script(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        // The first entry can't go up, the last can't go down.
        .assert_see("<button type=\"submit\" name=\"up\" value=\"c:name\" disabled")
        .assert_see("<button type=\"submit\" name=\"down\" value=\"c:name\" class")
        .assert_see("<button type=\"submit\" name=\"down\" value=\"c:released_on\" disabled")
        .assert_see("<button type=\"submit\" name=\"up\" value=\"c:price_cents\" disabled");

    let kept = app
        .post("/admin/columns/products")
        .acting_as(&admin)
        .from("/admin/products")
        .form([("offered[]", "sku"), ("shown[]", "sku"), ("down", "c:name")])
        .await;
    kept.assert_redirect_to("/admin/products");
    let cookie = kept.cookie(COOKIE).expect("the choice is kept in a cookie");
    let kept = app
        .post("/admin/columns/products")
        .acting_as(&admin)
        .from("/admin/products")
        .cookie(COOKIE, &cookie)
        .form([("up", "c:status")])
        .await;
    let cookie = kept.cookie(COOKIE).expect("the choice is kept in a cookie");
    app.get("/admin/products")
        .acting_as(&admin)
        .cookie(COOKIE, &cookie)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "<th scope=\"col\" data-col=\"sku\"",
            "<th scope=\"col\" data-col=\"name\"",
            "<th scope=\"col\" data-col=\"status\"",
            "<th scope=\"col\" data-col=\"price_cents\"",
            "<th scope=\"col\" data-col=\"released_on\"",
        ]);
    Ok(())
}

/// Without the script "Reset" sends the form and forgets the choice.
async fn reset_works_without_the_script(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    products(&app, 1).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("type=\"submit\" name=\"reset\" value=\"1\" data-columns-reset=\"\">");
    app.post("/admin/columns/products")
        .acting_as(&admin)
        .from("/admin/products")
        .cookie(COOKIE, r#"{"visible":{"sku":false}}"#)
        .form([("reset", "1"), ("offered[]", "sku")])
        .await
        .assert_redirect_to("/admin/products")
        .assert_cookie_expired(COOKIE);
    // Back only into the panel, as the user menu's forms.
    for elsewhere in ["https://evil.example/phish", "//evil.example/admin"] {
        app.post("/admin/columns/products")
            .acting_as(&admin)
            .header("referer", elsewhere)
            .form([("offered[]", "sku")])
            .await
            .assert_redirect_to("/admin/");
    }
    Ok(())
}

on_each_database! {
    the_table_starts_with_the_columns_it_shows_by_default => "navis_columns_1",
    the_choice_is_kept_and_the_table_drawn_by_it => "navis_columns_2",
    an_empty_choice_forgets_the_kept_one => "navis_columns_3",
    a_broken_choice_is_no_choice => "navis_columns_4",
    only_those_who_may_see_the_table_keep_a_choice => "navis_columns_5",
    the_manager_works_without_the_script => "navis_columns_6",
    a_group_box_works_without_the_script => "navis_columns_7",
    entries_move_without_the_script => "navis_columns_8",
    reset_works_without_the_script => "navis_columns_9",
    the_manager_is_one_column_unless_the_table_asks_for_more => "navis_columns_10",
}

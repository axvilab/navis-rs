//! The views users save of a list: each their own, opened as they were kept, changed, renamed and
//! deleted.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{Resource, Table};
use support::{Order, Product, User, app_with, on_each_database};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .searchable()
            .sortable()
            .column(Product::sku)
            .hidden_by_default()
            .tab("Drafts", Product::status.eq("draft"))
            .filter(Product::in_stock)
    }
}

/// Its list has none.
pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;

    fn table(table: Table<Order>) -> Table<Order> {
        table.without_saved_views()
    }
}

mod views_table {
    navis::views_table!();
}

async fn shop(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, mut other) = app_with(connection, |panel| panel.share_views(|user| user.id == 1)).await?;
    app.scope(async || {
        other.update().is_admin(true).await?;
        laravel::db::transaction(async |tx| views_table::migrate(tx).await).await
    })
    .await?;
    Ok((app, admin, other))
}

/// Saves the list at `list` under `name`, and gives the view's address.
async fn save(app: &Application, user: &User, list: &str, name: &str) -> String {
    let answer = app
        .post("/admin/products/_views")
        .acting_as(user)
        .form([("_list", list), ("name", name)])
        .await;
    answer.assert_redirect();
    answer.header("location").expect("the view").to_owned()
}

async fn change(app: &Application, user: &User, view: &str, form: &[(&str, &str)]) -> TestResponse {
    app.post(view).acting_as(user).form(form.to_vec()).await
}

async fn a_view_opens_as_it_was_kept(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, other) = shop(connection).await?;
    let list = "/admin/products?tab=drafts&search=Rope&sort=-name&page=3";
    let view = save(&app, &admin, list, "  Rope drafts ").await;
    let opened = app.get(&view).acting_as(&admin).await;
    let to = opened.header("location").expect("the list").to_owned();
    assert!(
        to.contains("tab=drafts") && to.contains("search=Rope") && to.contains("sort=-name"),
        "{to}"
    );
    assert!(to.contains("view=") && !to.contains("page="), "{to}");
    app.get(&to)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(">Rope drafts</span>")
        .assert_dont_see("data-changed")
        .assert_dont_see("Save the changes");
    // Another order is a change, which may be kept; the view goes along in every address.
    let sorted = to.replace("sort=-name", "sort=name");
    app.get(&sorted)
        .acting_as(&admin)
        .await
        .assert_see("data-changed")
        .assert_see("Save the changes");
    change(&app, &admin, &view, &[("_do", "save"), ("_list", &sorted)])
        .await
        .assert_redirect();
    let opened = app.get(&view).acting_as(&admin).await;
    assert!(opened.header("location").is_some_and(|to| to.contains("sort=name")));

    // Nobody else's.
    app.get("/admin/products")
        .acting_as(&other)
        .await
        .assert_ok()
        .assert_dont_see("Rope drafts");
    app.get(&view).acting_as(&other).await.assert_not_found();
    change(&app, &other, &view, &[("_do", "delete")])
        .await
        .assert_not_found();
    app.get(&sorted)
        .acting_as(&other)
        .await
        .assert_ok()
        .assert_dont_see("Rope drafts");
    Ok(())
}

async fn a_view_is_renamed_and_deleted(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    let view = save(&app, &admin, "/admin/products?sort=name", "By name").await;
    save(&app, &admin, "/admin/products", "All of them").await;
    let list = async || app.get("/admin/products").acting_as(&admin).await.text();
    // Without a name, or with one of another view, nothing changes.
    for name in ["", " ", "all OF them"] {
        change(&app, &admin, &view, &[("_do", "rename"), ("name", name)])
            .await
            .assert_redirect();
        assert!(list().await.contains(">By name</span>"), "{name:?}");
    }
    change(&app, &admin, &view, &[("_do", "rename"), ("name", "A to Z")])
        .await
        .assert_redirect();
    let page = list().await;
    assert!(page.contains(">A to Z</span>") && !page.contains("By name"));
    // The list stays as it was shown.
    let shown = "/admin/products?view=1&sort=name";
    change(&app, &admin, &view, &[("_do", "delete"), ("_list", shown)])
        .await
        .assert_redirect_to("/admin/products?sort=name");
    assert!(!list().await.contains("A to Z"));
    app.get(&view).acting_as(&admin).await.assert_not_found();
    Ok(())
}

async fn a_list_opens_with_the_view_chosen(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, other) = shop(connection).await?;
    let first = save(&app, &admin, "/admin/products?tab=drafts", "Drafts first").await;
    let second = save(&app, &admin, "/admin/products?sort=-name", "Z to A").await;
    let opened = async |user: &User, address: &str| {
        let answer = app.get(address).acting_as(user).await;
        answer.header("location").map(str::to_owned)
    };
    assert_eq!(opened(&admin, "/admin/products").await, None);
    for view in [&first, &second] {
        change(&app, &admin, view, &[("_do", "open_with")])
            .await
            .assert_redirect();
    }
    // The last one chosen, for its user alone.
    let to = opened(&admin, "/admin/products").await.expect("the view");
    assert!(to.contains("sort=-name") && to.contains("view=2"), "{to}");
    assert_eq!(opened(&other, "/admin/products").await, None);
    let page = app.get(&to).acting_as(&admin).await.assert_ok().text().to_string();
    assert_eq!(page.matches("nv-views-mark").count(), 1);

    // An address that says something of the list is what it says, and the plain list is still there,
    // with its links leading to it.
    for address in [
        "/admin/products?tab=drafts",
        "/admin/products?in_stock=1",
        "/admin/products?page=1",
    ] {
        assert_eq!(opened(&admin, address).await, None, "{address}");
    }
    let plain = app
        .get("/admin/products?page=1")
        .acting_as(&admin)
        .await
        .text()
        .to_string();
    assert!(!plain.contains("href=\"/admin/products\" hx-get"), "{plain}");

    change(&app, &admin, &second, &[("_do", "open_without")])
        .await
        .assert_redirect();
    assert_eq!(opened(&admin, "/admin/products").await, None);
    change(&app, &admin, &first, &[("_do", "open_with")])
        .await
        .assert_redirect();
    change(&app, &admin, &first, &[("_do", "delete")])
        .await
        .assert_redirect();
    assert_eq!(opened(&admin, "/admin/products").await, None);
    Ok(())
}

async fn a_view_is_shared_with_everyone(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, other) = shop(connection).await?;
    let view = save(&app, &admin, "/admin/products?tab=drafts", "To finish").await;
    let list = async |user: &User| app.get("/admin/products").acting_as(user).await.text().to_string();
    // Only those who may share do.
    let own = save(&app, &other, "/admin/products?sort=name", "By name").await;
    change(&app, &other, &own, &[("_do", "share")])
        .await
        .assert_unprocessable();
    let page = app.get(&own).acting_as(&other).await;
    let page = page.header("location").expect("the list").to_owned();
    app.get(&page)
        .acting_as(&other)
        .await
        .assert_dont_see("Share with everyone");

    change(&app, &admin, &view, &[("_do", "open_with")])
        .await
        .assert_redirect();
    change(&app, &admin, &view, &[("_do", "share")]).await.assert_redirect();
    let seen = list(&other).await;
    assert!(
        seen.contains("Shared with you") && seen.contains(">To finish</span>"),
        "{seen}"
    );
    // Its user has the list open with it, and nobody else.
    assert!(!seen.contains("nv-views-mark"));
    let opened = app.get(&view).acting_as(&other).await;
    let to = opened.header("location").expect("the list").to_owned();
    assert!(to.contains("tab=drafts"), "{to}");
    app.get(&to)
        .acting_as(&other)
        .await
        .assert_ok()
        .assert_dont_see("Rename or delete this view")
        .assert_dont_see("Stop sharing");
    for what in ["save", "rename", "delete", "unshare", "open_with"] {
        let answer = change(&app, &other, &view, &[("_do", what), ("name", "Mine now")]).await;
        answer.assert_forbidden();
    }
    // A name of somebody else's may be used too.
    save(&app, &other, "/admin/products", "To finish").await;

    change(&app, &admin, &view, &[("_do", "unshare")])
        .await
        .assert_redirect();
    assert!(!list(&other).await.contains("Shared with you"));
    app.get(&view).acting_as(&other).await.assert_not_found();
    Ok(())
}

async fn a_view_has_columns_of_its_own(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    let own = r#"{"visible":{"c:sku":true},"order":[],"groups":{}}"#;
    let chosen = app
        .post("/admin/columns/products")
        .acting_as(&admin)
        .form([("choices", own)])
        .await;
    let list = app
        .get("/admin/products")
        .acting_as(&admin)
        .with_cookies_from(&chosen)
        .await;
    let kept = list.text().to_string();
    let saved = app
        .post("/admin/products/_views")
        .acting_as(&admin)
        .form([("_list", "/admin/products?sort=name"), ("name", "By name")])
        .await;
    let view = saved.header("location").expect("the view").to_owned();
    // Opened, it keeps its columns apart: the list's own cookie isn't touched.
    let opened = app.get(&view).acting_as(&admin).with_cookies_from(&chosen).await;
    opened.assert_cookie_missing("navis_columns_products");
    let to = opened.header("location").expect("the list").to_owned();
    app.get(&to)
        .acting_as(&admin)
        .await
        .assert_see("/admin/columns/products?view=1\"");
    let changed = app
        .post("/admin/columns/products?view=1")
        .acting_as(&admin)
        .form([("choices", own)])
        .await;
    changed.assert_cookie("navis_view_columns_products", own);
    assert!(kept.contains("/admin/columns/products\""));
    Ok(())
}

async fn a_list_may_have_none(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_see("data-views-button");
    app.get("/admin/orders")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("data-views-button");
    app.post("/admin/orders/_views")
        .acting_as(&admin)
        .form([("name", "Mine")])
        .await
        .assert_not_found();
    Ok(())
}

on_each_database! {
    a_view_opens_as_it_was_kept => "navis_views_open",
    a_view_is_renamed_and_deleted => "navis_views_rename",
    a_list_opens_with_the_view_chosen => "navis_views_default",
    a_view_is_shared_with_everyone => "navis_views_shared",
    a_view_has_columns_of_its_own => "navis_views_columns",
    a_list_may_have_none => "navis_views_none",
}

//! The bell: notices kept for a user with `Notice::keep_for`, their count, the list, the page of
//! all of them, and marking them as read. Each user has their own only.

mod support;

use laravel::config::database::ConnectionConfig;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use navis::{Color, Notice};
use support::{User, app_with, on_each_database, sqlite};

mod table {
    navis::notices_table!();
}

/// An application whose panel has the bell, with two who may enter it.
async fn harbor(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, mut other) = app_with(connection, |panel| panel.bell()).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| table::migrate(tx).await).await?;
        other.update().is_admin(true).await
    })
    .await?;
    Ok((app, admin, other))
}

async fn keep(app: &Application, user: &User, notice: Notice) -> laravel::Result<()> {
    app.scope(async || notice.keep_for(user).await).await
}

async fn unread(app: &Application, user: &User) -> String {
    let answer = app.get("/admin/_notices/count").acting_as(user).await;
    answer.assert_ok();
    answer.text().to_string()
}

async fn a_kept_notice_waits_in_the_bell_until_it_is_opened(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, other) = harbor(connection).await?;
    let order = Notice::new("New order")
        .body("<b>Olena</b>")
        .link("Open", "/admin/orders");
    keep(&app, &admin, order).await?;

    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-bell-count>1</span>");
    app.get("/admin/_notices/latest")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-unread=\"1\"")
        .assert_see("href=\"/admin/_notices/1\"")
        .assert_see("&lt;b&gt;Olena")
        .assert_dont_see("<html");
    assert_eq!(unread(&app, &other).await, "0");

    app.get("/admin/_notices/1")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/orders");
    assert_eq!(unread(&app, &admin).await, "0");
    app.get("/admin/_notices")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("nv-bell-item is-read")
        .assert_see("New order");
    Ok(())
}

async fn a_user_reads_only_their_own(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, other) = harbor(connection).await?;
    keep(&app, &admin, Notice::new("For the admin").link("Open", "/admin/orders")).await?;

    app.get("/admin/_notices/1").acting_as(&other).await.assert_not_found();
    app.get("/admin/_notices")
        .acting_as(&other)
        .await
        .assert_ok()
        .assert_dont_see("For the admin")
        .assert_see("No notifications yet");
    for sent in [vec![("id", "1")], vec![]] {
        app.post("/admin/_notices/read").acting_as(&other).form(sent).await;
    }
    assert_eq!(unread(&app, &admin).await, "1");
    assert_eq!(app.get("/admin/_notices/count").await.text(), "0");
    Ok(())
}

async fn notices_are_marked_as_read_one_or_all(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = harbor(connection).await?;
    for title in ["One", "Two", "Three"] {
        keep(&app, &admin, Notice::new(title).color(Color::Warning)).await?;
    }
    // From the list, which gets itself back.
    app.post("/admin/_notices/read")
        .acting_as(&admin)
        .header("navis-bell", "1")
        .form([("id", "2")])
        .await
        .assert_ok()
        .assert_see("data-unread=\"2\"");
    // From the page, without the script.
    app.post("/admin/_notices/read")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/_notices");
    assert_eq!(unread(&app, &admin).await, "0");
    Ok(())
}

async fn old_notices_go_as_new_ones_are_kept(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, other) = harbor(connection).await?;
    for (title, user) in [("Read", &admin), ("Unread", &admin), ("Another's", &other)] {
        keep(&app, user, Notice::new(title)).await?;
    }
    app.post("/admin/_notices/read")
        .acting_as(&admin)
        .form([("id", "1")])
        .await;
    let ago = |days: i64| laravel::now().timestamp().checked_sub((days * 24).hours());
    app.scope(async || {
        laravel::db::table("navis_notices")
            .filter(laravel::db::col("id").eq(1))
            .update(laravel::db::values! { read_at: ago(31)? })
            .await?;
        laravel::db::table("navis_notices")
            .update(laravel::db::values! { created_at: ago(60)? })
            .await
    })
    .await?;
    keep(&app, &admin, Notice::new("New")).await?;
    app.get("/admin/_notices")
        .acting_as(&admin)
        .await
        .assert_see_in_order(&["New", "Unread"])
        .assert_dont_see(">Read</span>");
    assert_eq!(unread(&app, &other).await, "1");
    Ok(())
}

on_each_database! {
    a_kept_notice_waits_in_the_bell_until_it_is_opened => "navis_bell_opened",
    a_user_reads_only_their_own => "navis_bell_own",
    notices_are_marked_as_read_one_or_all => "navis_bell_read",
    old_notices_go_as_new_ones_are_kept => "navis_bell_old",
}

#[tokio::test]
async fn older_notices_are_on_the_next_page() -> laravel::Result<()> {
    let (app, admin, _) = harbor(sqlite()).await?;
    for n in 1..=26 {
        keep(&app, &admin, Notice::new(format!("Notice {n}."))).await?;
    }
    app.get("/admin/_notices")
        .acting_as(&admin)
        .await
        .assert_see("Notice 26.")
        .assert_dont_see("Notice 1.")
        .assert_see("/admin/_notices?before=2");
    app.get("/admin/_notices?before=2")
        .acting_as(&admin)
        .await
        .assert_see("Notice 1.")
        .assert_see("name=\"back\" value=\"/admin/_notices?before=2\"");
    // Marked as read there, the same page comes back; another site's address doesn't.
    for (back, to) in [
        ("/admin/_notices?before=2", "/admin/_notices?before=2"),
        ("https://example.com/admin", "/admin/_notices"),
    ] {
        app.post("/admin/_notices/read")
            .acting_as(&admin)
            .form([("id", "1"), ("back", back)])
            .await
            .assert_redirect_to(to);
    }
    Ok(())
}

#[tokio::test]
async fn an_unsafe_link_leads_nowhere() -> laravel::Result<()> {
    let (app, admin, _) = harbor(sqlite()).await?;
    keep(&app, &admin, Notice::new("Odd").link("Open", "javascript:alert(1)")).await?;
    app.get("/admin/_notices/latest")
        .acting_as(&admin)
        .await
        .assert_dont_see("javascript:")
        .assert_dont_see("href=\"/admin/_notices/1\"");
    app.get("/admin/_notices/1")
        .acting_as(&admin)
        .await
        .assert_redirect_to("/admin/_notices");
    Ok(())
}

/// The bell without its table: the panel works, and the bell shows no number.
#[tokio::test]
async fn the_panel_works_before_the_table_is_made() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel.bell()).await?;
    app.get("/admin")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-bell-count hidden");
    Ok(())
}

#[tokio::test]
async fn a_panel_without_the_bell_has_none() -> laravel::Result<()> {
    let (app, admin, _) = app_with(sqlite(), |panel| panel).await?;
    app.get("/admin").acting_as(&admin).await.assert_dont_see("data-bell");
    app.get("/admin/_notices").acting_as(&admin).await.assert_not_found();
    Ok(())
}

#[tokio::test]
async fn markdown_is_drawn_and_nothing_unsafe_gets_through() -> laravel::Result<()> {
    let (app, admin, _) = harbor(sqlite()).await?;
    let text = "**12** to fix\n\n<script>alert(1)</script><img src=x onerror=alert(2)>\n\n[bad](javascript:alert(3))";
    keep(&app, &admin, Notice::new("Imported").markdown(text)).await?;
    for page in ["/admin/_notices", "/admin/_notices/latest"] {
        app.get(page)
            .acting_as(&admin)
            .await
            .assert_ok()
            .assert_see("<strong>12</strong> to fix")
            .assert_see(">bad</a>")
            .assert_dont_see("alert(");
    }
    Ok(())
}

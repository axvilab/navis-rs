//! A belongs-to's field picks from the related resource: `GET {panel}/pick/{resource}/{field}`
//! offers a page of the records the user sees there, narrowed as the field asks, found by the
//! related resource's search; `<option>`s for the script, a page of links back to the form
//! without it.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsTo, create, model};
use laravel::testing::prelude::*;
use navis::{Form, Resource, Table};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Post {
    pub id: i64,
    pub user_id: i64,
    pub title: String,
    #[belongs_to(foreign_key = "user_id")]
    pub author: BelongsTo<User>,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    #[validate(required)]
    pub title: String,
    pub user_id: i64,
}

pub struct Posts;

#[navis::resource(input = StorePost, relations(author))]
impl Resource for Posts {
    type Model = Post;

    fn form(form: Form<Post>) -> Form<Post> {
        form.field(Post::title)
            .field(Post::author)
            .options(|users: Builder<User>| users.filter(User::is_admin.eq(false)))
    }
}

/// Only admins see the users, and nobody sees the clerks there.
pub struct UserPolicy;

#[laravel::auth::policy]
impl UserPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin
    }
    pub fn create(_user: &User) -> bool {
        false
    }
    pub fn view(_user: &User, _record: &User) -> bool {
        false
    }
    pub fn update(_user: &User, _record: &User) -> bool {
        false
    }
    pub fn delete(_user: &User, _record: &User) -> bool {
        false
    }
}

pub struct Users;

#[navis::resource(policy = UserPolicy)]
impl Resource for Users {
    type Model = User;

    fn query(query: Builder<User>, _user: &User) -> Builder<User> {
        query.filter(User::is_clerk.eq(false))
    }

    fn table(table: Table<User>) -> Table<User> {
        table.column(User::name).searchable().sortable().column(User::email)
    }
}

/// The posts table, a post by the admin, a clerk, and `count` more writers.
async fn blog(connection: ConnectionConfig, count: i64) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("posts", |table| {
                        table.id();
                        table.big_integer("user_id");
                        table.string("title");
                    })
                    .await
            })
            .await?;
            create!(Post {
                user_id: admin.id,
                title: "Hello"
            })
            .await?;
            let clerk = create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await?;
            writers(1, count).await?;
            Ok::<_, laravel::Error>(clerk)
        })
        .await?;
    Ok((app, admin, clerk))
}

/// Writers numbered `from` to `to`.
async fn writers(from: i64, to: i64) -> laravel::Result<()> {
    for number in from..=to {
        create!(User {
            name: format!("Writer {number:02}"),
            email: format!("writer{number}@example.com"),
            password: "demo-password"
        })
        .await?;
    }
    Ok(())
}

async fn a_script_gets_the_options_it_may_pick(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 2).await?;
    let options = app
        .get("/admin/pick/posts/user_id")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await;
    options
        .assert_ok()
        .assert_see(">Casey Customer</option>")
        .assert_see(">Writer 01</option>")
        // Narrowed by the field, and outside the users' scope.
        .assert_dont_see("Demo Admin")
        .assert_dont_see(">Clerk<")
        .assert_header_missing("Navis-Pick-Next");
    // Found by the users' own search.
    app.get("/admin/pick/posts/user_id?search=writer+02")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await
        .assert_ok()
        .assert_see(">Writer 02</option>")
        .assert_dont_see("Writer 01")
        .assert_dont_see("Casey");
    // A search for someone outside the scope finds nothing.
    app.get("/admin/pick/posts/user_id?search=clerk")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await
        .assert_ok()
        .assert_dont_see("<option");
    Ok(())
}

async fn the_options_come_a_page_at_a_time(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 24).await?;
    let first = app
        .get("/admin/pick/posts/user_id")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await;
    first.assert_ok().assert_header("Navis-Pick-Next", "2");
    assert_eq!(first.text().matches("<option").count(), 20);
    let second = app
        .get("/admin/pick/posts/user_id?page=2")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await;
    second.assert_ok().assert_header_missing("Navis-Pick-Next");
    // Casey and 24 writers, 20 on the first page.
    assert_eq!(second.text().matches("<option").count(), 5);
    Ok(())
}

async fn without_the_script_the_records_lead_back_to_the_form(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 1).await?;
    app.get("/admin/pick/posts/user_id?key=1&back=%2Fadmin%2Fposts%2F1%2Fedit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<title>Author")
        .assert_see("<h1 class=\"nv-page-title\">Author</h1>")
        .assert_see("<p class=\"nv-pick-hint\">Choose one to put in the form.</p>")
        .assert_see_in_order(&[
            "href=\"/admin/posts\"",
            ">Posts<",
            "href=\"/admin/posts/1/edit\"",
            ">Post: edit<",
        ])
        .assert_see("<input type=\"hidden\" name=\"key\" value=\"1\">")
        .assert_see("href=\"/admin/posts/1/edit?_picked%5Buser_id%5D=")
        .assert_see(">Writer 01</a>");
    // Anywhere else isn't the form: the records are shown, but lead nowhere.
    app.get("/admin/pick/posts/user_id?back=https%3A%2F%2Fevil.example%2F")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("evil.example")
        .assert_see("<span class=\"nv-pick-record\">Writer 01</span>");
    Ok(())
}

async fn a_picker_is_refused_where_the_user_may_not_use_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = blog(connection, 1).await?;
    // The clerk doesn't see the users.
    app.get("/admin/pick/posts/user_id")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    // A record the admin can't change, because there is none.
    app.get("/admin/pick/posts/user_id?key=999")
        .acting_as(&admin)
        .await
        .assert_forbidden();
    // A field that picks nothing, and one that isn't there.
    app.get("/admin/pick/posts/title")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.get("/admin/pick/posts/nothing")
        .acting_as(&admin)
        .await
        .assert_not_found();
    Ok(())
}

/// One query a page of options, however many records there are; one more to find the record
/// whose form asks.
async fn a_page_of_options_is_one_query(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 3).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/users").acting_as(&admin).await.assert_ok();
    let count = async || {
        let (new, new_queries) = log
            .count(
                app.get("/admin/pick/posts/user_id?search=writer")
                    .acting_as(&admin)
                    .header("HX-Request", "true"),
            )
            .await;
        new.assert_ok();
        let (edit, edit_queries) = log
            .count(
                app.get("/admin/pick/posts/user_id?key=1")
                    .acting_as(&admin)
                    .header("HX-Request", "true"),
            )
            .await;
        edit.assert_ok();
        (new_queries, edit_queries)
    };
    let (few_new, few_edit) = count().await;
    app.scope(async || writers(4, 50).await).await?;
    let (many_new, many_edit) = count().await;
    assert_queries("the options for a new post", &few_new, &many_new, 1);
    assert_queries("the options for a post", &few_edit, &many_edit, 2);
    Ok(())
}

/// A page past any the records have is empty, however far, not an error of the database.
async fn a_page_past_the_last_is_empty(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection, 2).await?;
    for page in ["1000", "18446744073709551615"] {
        app.get(format!("/admin/pick/posts/user_id?page={page}"))
            .acting_as(&admin)
            .header("hx-request", "true")
            .await
            .assert_ok()
            .assert_dont_see("<option");
    }
    Ok(())
}

on_each_database! {
    a_page_past_the_last_is_empty => "navis_pick_past_last",
    a_script_gets_the_options_it_may_pick => "navis_pick_1",
    the_options_come_a_page_at_a_time => "navis_pick_2",
    without_the_script_the_records_lead_back_to_the_form => "navis_pick_3",
    a_picker_is_refused_where_the_user_may_not_use_it => "navis_pick_4",
    a_page_of_options_is_one_query => "navis_pick_5",
}

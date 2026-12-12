//! What a form starts with, the resource's `create` and `edit`, and where it goes once saved:
//! back, to the record's page or to its edit form, as the panel or the form says, and whether it
//! offers "Create & create another".
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{create, model};
use laravel::prelude::Inject;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use navis::{Actions, AfterSave, Form, PageContext, Panel, Place, RecordContext, Resource};
use serde::Serialize;
use support::{User, app_serving, app_with, on_each_database};

/// A service the application binds, for a `create` to take.
pub struct Greeter {
    pub word: &'static str,
}

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub status: String,
    pub author_id: Option<i64>,
    pub publish_at: Option<Timestamp>,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct PostInput {
    #[validate(required)]
    pub title: String,
    pub status: String,
    pub author_id: Option<i64>,
    pub publish_at: Option<Timestamp>,
}

pub struct Posts;

#[navis::resource(input = PostInput)]
impl Resource for Posts {
    type Model = Post;

    fn form(form: Form<Post>) -> Form<Post> {
        form.create_in(Place::Modal)
    }

    /// A new post: a draft of the signed-in user's, to be published at ten in the morning, UTC.
    async fn create(cx: PageContext<User>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({
            "title": format!("Notes of {}", cx.user().name),
            "status": "draft",
            "author_id": cx.user().id,
            "publish_at": "2026-12-11T10:00:00Z",
            "not_a_field": "ignored",
        }))
    }

    /// A post's form shows its title as edited; the other fields as the post holds them.
    async fn edit(cx: RecordContext<User, Post>) -> navis::Result<impl Serialize> {
        let post = cx.into_record();
        Ok(serde_json::json!({ "title": format!("{} (edited)", post.title) }))
    }
}

#[model]
pub struct Note {
    pub id: i64,
    pub body: String,
}

#[laravel::input(fills = Note)]
#[validate(anyone)]
pub struct NoteInput {
    #[validate(required)]
    pub body: String,
}

pub struct Notes;

#[navis::resource(input = NoteInput)]
impl Resource for Notes {
    type Model = Note;

    fn form(form: Form<Note>) -> Form<Note> {
        form.after_create(AfterSave::View)
            .after_update(AfterSave::Back)
            .without_create_another()
    }

    /// A new note starts with the greeting the application binds; a note's form, without an
    /// `edit`, shows the note.
    async fn create(greeter: Inject<Greeter>, _cx: PageContext<User>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({ "body": greeter.word }))
    }
}

/// Tags have no page of their own.
#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[laravel::input(fills = Tag)]
#[validate(anyone)]
pub struct TagInput {
    #[validate(required)]
    pub name: String,
}

pub struct Tags;

#[navis::resource(input = TagInput)]
impl Resource for Tags {
    type Model = Tag;

    fn form(form: Form<Tag>) -> Form<Tag> {
        form.after_create(AfterSave::View).after_update(AfterSave::Edit)
    }

    fn actions(actions: Actions<Tag>) -> Actions<Tag> {
        actions.without_view()
    }
}

/// The tables of the posts, the notes and the tags, and a post and a note to change.
async fn tables(app: &Application) -> laravel::Result<()> {
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("posts", |table| {
                    table.id();
                    table.string("title");
                    table.string("status");
                    table.big_integer("author_id").nullable();
                    table.timestamp("publish_at").nullable();
                })
                .await?;
            tx.schema()
                .create("notes", |table| {
                    table.id();
                    table.string("body");
                })
                .await?;
            tx.schema()
                .create("tags", |table| {
                    table.id();
                    table.string("name");
                })
                .await
        })
        .await?;
        create!(Post {
            title: "First",
            status: "published"
        })
        .await?;
        create!(Note { body: "A note" }).await?;
        create!(Tag { name: "Rust" }).await
    })
    .await?;
    Ok(())
}

/// The application with the panel as `change` makes it, and its tables.
async fn blog(
    connection: ConnectionConfig,
    change: impl FnOnce(Panel<User>) -> Panel<User> + Send + 'static,
) -> laravel::Result<(Application, User)> {
    let (app, admin, _) = app_with(connection, change).await?;
    tables(&app).await?;
    Ok((app, admin))
}

/// A request the script sends from a dialog.
fn from_dialog(request: TestRequest) -> TestRequest {
    request
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .header("hx-current-url", "http://localhost/admin/posts")
}

async fn create_fills_the_new_form(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, |panel| panel).await?;

    app.get("/admin/posts/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("value=\"Notes of Demo Admin\"")
        .assert_see("value=\"draft\"")
        // A moment given in UTC shows on the panel's clock, Kyiv's.
        .assert_see("value=\"2026-12-11T12:00\"")
        .assert_dont_see("ignored");
    // In a dialog too.
    from_dialog(app.get("/admin/posts/create").acting_as(&admin))
        .header("hx-target", "nv-overlay")
        .await
        .assert_ok()
        .assert_see("value=\"draft\"");
    Ok(())
}

async fn create_takes_a_service(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app_serving(
        connection,
        |_| {},
        |services| {
            services.instance(Greeter { word: "Ahoy" });
        },
    )
    .await?;
    tables(&app).await?;

    app.get("/admin/notes/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Ahoy");
    Ok(())
}

async fn edit_changes_what_the_form_shows(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, |panel| panel).await?;

    app.get("/admin/posts/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("value=\"First (edited)\"")
        // A field `edit` leaves out shows the record's value.
        .assert_see("value=\"published\"");
    // Without `edit` the form shows the record.
    app.get("/admin/notes/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("A note");
    Ok(())
}

async fn what_was_typed_wins_over_create(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, |panel| panel).await?;

    let refused = app
        .post("/admin/posts")
        .acting_as(&admin)
        .from("/admin/posts/create")
        .form([("title", ""), ("status", "archived")])
        .await;
    refused.assert_redirect_back_with_errors(&["title"]);
    app.get("/admin/posts/create")
        .acting_as(&admin)
        .with_cookies_from(&refused)
        .await
        .assert_ok()
        .assert_see("value=\"archived\"")
        .assert_dont_see("value=\"draft\"");

    // A dialog's form comes back with what was typed too.
    from_dialog(app.post("/admin/posts").acting_as(&admin))
        .form([("title", ""), ("status", "archived")])
        .await
        .assert_unprocessable()
        .assert_see("value=\"archived\"")
        .assert_dont_see("value=\"draft\"");
    Ok(())
}

async fn create_another_starts_from_create(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, |panel| panel).await?;

    let again = app
        .post("/admin/posts")
        .acting_as(&admin)
        .form([("title", "Second"), ("status", "published"), ("_another", "1")])
        .await;
    again.assert_redirect_to("/admin/posts/create?back=%2Fadmin%2Fposts");
    app.get("/admin/posts/create?back=%2Fadmin%2Fposts")
        .acting_as(&admin)
        .with_cookies_from(&again)
        .await
        .assert_ok()
        .assert_see("value=\"draft\"")
        .assert_dont_see("value=\"Second\"");

    // In a dialog, the fresh form comes back in place, from `create` again.
    from_dialog(app.post("/admin/posts").acting_as(&admin))
        .form([("title", "Third"), ("status", "published"), ("_another", "1")])
        .await
        .assert_ok()
        .assert_see("id=\"nv-dialog-form\"")
        .assert_see("value=\"draft\"")
        .assert_dont_see("value=\"Third\"");
    app.assert_database_count("posts", 3).await;
    Ok(())
}

async fn saving_goes_back_by_default(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, |panel| panel).await?;

    app.post("/admin/posts")
        .acting_as(&admin)
        .form([
            ("title", "Second"),
            ("status", "draft"),
            ("back", "/admin/posts?sort=title"),
        ])
        .await
        .assert_redirect_to("/admin/posts?sort=title");
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "First"), ("status", "draft")])
        .await
        .assert_redirect_to("/admin/posts");
    Ok(())
}

async fn the_panel_says_where_saving_goes(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, |panel| {
        panel.after_create(AfterSave::Edit).after_update(AfterSave::View)
    })
    .await?;

    app.post("/admin/posts")
        .acting_as(&admin)
        .form([("title", "Second"), ("status", "draft")])
        .await
        .assert_redirect_to("/admin/posts/2/edit");
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "First"), ("status", "draft")])
        .await
        .assert_redirect_to("/admin/posts/1");

    // A dialog navigates the page there.
    from_dialog(app.post("/admin/posts").acting_as(&admin))
        .form([("title", "Third"), ("status", "draft")])
        .await
        .assert_ok()
        .assert_header_contains("hx-location", "\"path\":\"/admin/posts/3/edit\"")
        .assert_header_contains("hx-location", "\"target\":\"body\"");

    // A form's own word wins: the note goes to its page once created, and back once changed.
    app.post("/admin/notes")
        .acting_as(&admin)
        .form([("body", "Another")])
        .await
        .assert_redirect_to("/admin/notes/2");
    app.post("/admin/notes/1")
        .acting_as(&admin)
        .form([("body", "Changed")])
        .await
        .assert_redirect_to("/admin/notes");
    Ok(())
}

async fn view_without_a_page_goes_back(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, |panel| panel).await?;

    // Tags have no page of their own: back to their table.
    app.post("/admin/tags")
        .acting_as(&admin)
        .form([("name", "Laravel")])
        .await
        .assert_redirect_to("/admin/tags");
    app.post("/admin/tags/1")
        .acting_as(&admin)
        .form([("name", "Rust")])
        .await
        .assert_redirect_to("/admin/tags/1/edit");
    Ok(())
}

async fn create_another_may_be_taken_away(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, |panel| panel).await?;
    app.get("/admin/tags/create")
        .acting_as(&admin)
        .await
        .assert_see("name=\"_another\"");
    // By a form: `_another` is then ignored.
    app.post("/admin/notes")
        .acting_as(&admin)
        .form([("body", "Another"), ("_another", "1")])
        .await
        .assert_redirect_to("/admin/notes/2");
    Ok(())
}

async fn the_panel_may_take_create_another_away(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, Panel::without_create_another).await?;
    app.get("/admin/tags/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("name=\"_another\"");
    app.post("/admin/tags")
        .acting_as(&admin)
        .form([("name", "Laravel"), ("_another", "1")])
        .await
        .assert_redirect_to("/admin/tags");
    Ok(())
}

on_each_database! {
    create_fills_the_new_form => "navis_form_start_create",
    create_takes_a_service => "navis_form_start_service",
    edit_changes_what_the_form_shows => "navis_form_start_edit",
    what_was_typed_wins_over_create => "navis_form_start_old",
    create_another_starts_from_create => "navis_form_start_another",
    saving_goes_back_by_default => "navis_form_start_back",
    the_panel_says_where_saving_goes => "navis_form_start_panel",
    view_without_a_page_goes_back => "navis_form_start_no_view",
    create_another_may_be_taken_away => "navis_form_start_without_another",
    the_panel_may_take_create_another_away => "navis_form_start_panel_without_another",
}

//! Fields that know which form they are in: shown but never sent (`disabled`), set once and then
//! frozen (`disabled_on_edit`), only in the form for a new record or only in the form for a
//! record; and a resource whose one input goes without one of its forms.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::validation::Sometimes;
use navis::{Actions, Form, Resource};
use support::{app, on_each_database};

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub slug: String,
    pub number: Option<String>,
    pub secret: Option<String>,
    pub notes: Option<String>,
}

/// One input for both forms: what one of them doesn't send, it may leave out.
#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct PostInput {
    #[validate(required)]
    pub title: String,
    #[validate(required)]
    pub slug: Sometimes<String>,
    pub number: Sometimes<Option<String>>,
    pub secret: Sometimes<Option<String>>,
    pub notes: Sometimes<Option<String>>,
}

pub struct Posts;

#[navis::resource(input = PostInput)]
impl Resource for Posts {
    type Model = Post;

    fn form(form: Form<Post>) -> Form<Post> {
        form.field(Post::slug)
            .disabled_on_edit()
            .field(Post::number)
            .disabled()
            .field(Post::secret)
            .only_on_create()
            .field(Post::notes)
            .only_on_edit()
    }
}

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

/// Tags are changed, never created here.
pub struct Tags;

#[navis::resource(input = TagInput)]
impl Resource for Tags {
    type Model = Tag;

    fn actions(actions: Actions<Tag>) -> Actions<Tag> {
        actions.without_create()
    }
}

#[model]
pub struct Label {
    pub id: i64,
    pub name: String,
}

#[laravel::input(fills = Label)]
#[validate(anyone)]
pub struct LabelInput {
    #[validate(required)]
    pub name: String,
}

/// Labels are created, never changed.
pub struct Labels;

#[navis::resource(input = LabelInput)]
impl Resource for Labels {
    type Model = Label;

    fn actions(actions: Actions<Label>) -> Actions<Label> {
        actions.without_edit()
    }
}

/// The application with the panel, its tables, a post numbered N-1, a tag and a label.
async fn blog(connection: ConnectionConfig) -> laravel::Result<(Application, support::User)> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("posts", |table| {
                    table.id();
                    table.string("title");
                    table.string("slug");
                    table.string("number").nullable();
                    table.string("secret").nullable();
                    table.string("notes").nullable();
                })
                .await?;
            tx.schema()
                .create("tags", |table| {
                    table.id();
                    table.string("name");
                })
                .await?;
            tx.schema()
                .create("labels", |table| {
                    table.id();
                    table.string("name");
                })
                .await
        })
        .await?;
        create!(Post {
            title: "First",
            slug: "first",
            number: "N-1",
            secret: "kept",
        })
        .await?;
        create!(Tag { name: "Rust" }).await?;
        create!(Label { name: "New" }).await
    })
    .await?;
    Ok((app, admin))
}

async fn a_disabled_field_is_shown_but_never_saved(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection).await?;

    // Shown with the record's value, in a disabled fieldset, so the browser never sends it.
    app.get("/admin/posts/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "<fieldset class=\"nv-form-disabled\" disabled>",
            "name=\"number\"",
            "value=\"N-1\"",
        ]);
    app.get("/admin/posts/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&["<fieldset class=\"nv-form-disabled\" disabled>", "name=\"number\""]);

    // Sent anyway: dropped before the input struct reads it, from either form.
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "First, again"), ("number", "HACKED")])
        .await
        .assert_redirect_to("/admin/posts");
    app.post("/admin/posts")
        .acting_as(&admin)
        .form([("title", "Second"), ("slug", "second"), ("number", "HACKED")])
        .await
        .assert_redirect_to("/admin/posts");
    let (first, second) = app
        .scope(async || {
            let first = Post::find(1).await?.expect("the first post");
            let second = Post::find(2).await?.expect("the second post");
            Ok::<_, laravel::Error>((first, second))
        })
        .await?;
    assert_eq!(first.title, "First, again");
    assert_eq!(first.number.as_deref(), Some("N-1"));
    assert_eq!(second.number, None);
    Ok(())
}

async fn disabled_on_edit_is_set_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection).await?;

    // A field to fill in the form for a new record, required as its input says.
    let new = app.get("/admin/posts/create").acting_as(&admin).await;
    new.assert_ok();
    let page = new.text();
    let slug = page.find("name=\"slug\"").expect("the slug field");
    let frozen = page
        .find("<fieldset class=\"nv-form-disabled\" disabled>")
        .expect("the number field");
    assert!(
        frozen > slug,
        "the slug field is not disabled in the form for a new record"
    );
    app.post("/admin/posts")
        .acting_as(&admin)
        .form([("title", "Second"), ("slug", "second")])
        .await
        .assert_redirect_to("/admin/posts");

    // Shown, frozen, in the form for a record; what is sent for it changes nothing.
    app.get("/admin/posts/2/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[
            "<fieldset class=\"nv-form-disabled\" disabled>",
            "name=\"slug\"",
            "value=\"second\"",
        ]);
    app.post("/admin/posts/2")
        .acting_as(&admin)
        .form([("title", "Second, edited"), ("slug", "changed")])
        .await
        .assert_redirect_to("/admin/posts");
    let post = app.scope(async || Post::find(2).await).await?.expect("the second post");
    assert_eq!(post.title, "Second, edited");
    assert_eq!(post.slug, "second");
    Ok(())
}

async fn only_on_one_form_shows_there_alone(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection).await?;

    app.get("/admin/posts/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("name=\"secret\"")
        .assert_dont_see("name=\"notes\"");
    app.get("/admin/posts/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("name=\"notes\"")
        .assert_dont_see("name=\"secret\"");

    // Each form drops what only the other one sends.
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "First"), ("notes", "Checked"), ("secret", "changed")])
        .await
        .assert_redirect_to("/admin/posts");
    app.post("/admin/posts")
        .acting_as(&admin)
        .form([
            ("title", "Second"),
            ("slug", "second"),
            ("secret", "s3"),
            ("notes", "early"),
        ])
        .await
        .assert_redirect_to("/admin/posts");
    let (first, second) = app
        .scope(async || {
            let first = Post::find(1).await?.expect("the first post");
            let second = Post::find(2).await?.expect("the second post");
            Ok::<_, laravel::Error>((first, second))
        })
        .await?;
    assert_eq!(first.notes.as_deref(), Some("Checked"));
    assert_eq!(first.secret.as_deref(), Some("kept"));
    assert_eq!(second.secret.as_deref(), Some("s3"));
    assert_eq!(second.notes, None);
    Ok(())
}

async fn a_resource_goes_without_create_or_edit(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection).await?;

    // Without create: no button, and its addresses answer as for a resource without that form.
    app.get("/admin/tags")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("href=\"/admin/tags/create\"")
        .assert_see("href=\"/admin/tags/1/edit\"");
    app.get("/admin/tags/create").acting_as(&admin).await.assert_forbidden();
    app.post("/admin/tags")
        .acting_as(&admin)
        .form([("name", "Laravel")])
        .await
        .assert_not_found();
    app.get("/admin/tags/1/edit").acting_as(&admin).await.assert_ok();

    // Without edit: the same for the form for a record.
    app.get("/admin/labels")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/labels/create\"")
        .assert_dont_see("href=\"/admin/labels/1/edit\"");
    app.get("/admin/labels/1/edit")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.post("/admin/labels/1")
        .acting_as(&admin)
        .form([("name", "Old")])
        .await
        .assert_not_found();
    app.assert_database_has("labels", serde_json::json!({ "id": 1, "name": "New" }))
        .await;
    app.assert_database_count("tags", 1).await;
    Ok(())
}

on_each_database! {
    a_disabled_field_is_shown_but_never_saved => "navis_operation_disabled",
    disabled_on_edit_is_set_once => "navis_operation_disabled_on_edit",
    only_on_one_form_shows_there_alone => "navis_operation_only_on",
    a_resource_goes_without_create_or_edit => "navis_operation_without",
}

//! A resource is the framework's resource controller: its own `store`, `update` and `destroy`
//! get what Navis prepared (the checked input, the filled builder, the record) after any of the
//! framework's extractors, in one transaction with the record's links, and its `allowed` says who
//! may, in place of a policy.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{BelongsToMany, CreateBuilder, UpdateBuilder, create, model};
use laravel::prelude::Inject;
use laravel::testing::prelude::*;
use laravel::validation::{Sometimes, invalid};
use navis::{Operation, PageContext, RecordContext, Resource};
use support::{User, app_serving, on_each_database};

/// A service the application binds, for a handler to take.
pub struct Greeter {
    pub word: &'static str,
}

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    pub slug: String,
    pub author_id: Option<i64>,
    pub summary: Option<String>,
    pub greeting: Option<String>,
    pub password: Option<String>,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag>,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

/// What a new post is written from: no summary yet, and a password it must have.
#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    #[validate(required)]
    pub title: String,
    #[validate(required, unique(Post::slug))]
    pub slug: String,
    #[validate(required)]
    pub password: String,
    #[fill(skip)]
    pub tags: Vec<i64>,
}

/// What a post is changed from: a summary too, and a password only when one is typed.
#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct UpdatePost {
    #[validate(required)]
    pub title: String,
    #[validate(required, unique(Post::slug, ignore = route("key")))]
    pub slug: String,
    pub summary: Option<String>,
    #[validate(min_length(3))]
    pub password: Sometimes<String>,
    #[fill(skip)]
    pub tags: Vec<i64>,
}

pub struct Posts;

#[navis::resource(sync(tags))]
impl Resource for Posts {
    type Model = Post;

    async fn store(
        greeter: Inject<Greeter>,
        cx: PageContext<User>,
        input: &StorePost,
        create: CreateBuilder<Post>,
    ) -> navis::Result<Post> {
        if input.title == "Taken" {
            invalid!(title => "Pick another one: this one is reserved.");
        }
        let post = create
            .set(Post::author_id, cx.user().id)
            .set(Post::greeting, greeter.word)
            .await?;
        if input.title == "Fail" {
            post.tags().attach([1_i64]).await?;
            return Err(laravel::Error::msg("refused"));
        }
        Ok(post)
    }

    async fn update(
        cx: RecordContext<User, Post>,
        input: &UpdatePost,
        update: UpdateBuilder<'_, Post>,
    ) -> navis::Result<()> {
        if input.title == "Fail" {
            update.await?;
            return Err(laravel::Error::msg("refused"));
        }
        update
            .set(Post::greeting, format!("changed by {}", cx.user().name))
            .await
    }

    /// A post whose title starts with "Keep" is archived, not deleted.
    async fn destroy(cx: RecordContext<User, Post>, mut post: Post) -> navis::Result<()> {
        if post.title.starts_with("Keep") {
            let by = format!("archived by {}", cx.user().name);
            return post.update().title("Archived").summary(Some(by)).await;
        }
        post.delete().await
    }
}

pub struct Tags;

#[navis::resource]
impl Resource for Tags {
    type Model = Tag;
}

/// A note: everyone in the panel reads them, only its author changes or deletes one.
#[model]
pub struct Note {
    pub id: i64,
    pub body: String,
    pub author_id: i64,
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

    /// The model's own create builder, with a setter per column.
    async fn store(cx: PageContext<User>, _input: &NoteInput, create: NoteCreate) -> navis::Result<Note> {
        create.author_id(cx.user().id).await
    }

    async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Note>) -> bool {
        match operation {
            Operation::Update(note) | Operation::Delete(note) => note.author_id == cx.user().id,
            Operation::ViewAny | Operation::View(_) | Operation::Create => true,
        }
    }
}

/// The application, its tables, the tags Rust (1) and Laravel (2), and a clerk.
async fn blog(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app_serving(
        connection,
        |_| {},
        |services| {
            services.instance(Greeter { word: "Ahoy" });
        },
    )
    .await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("posts", |table| {
                        table.id();
                        table.string("title");
                        table.string("slug").unique();
                        table.big_integer("author_id").nullable();
                        table.text("summary").nullable();
                        table.string("greeting").nullable();
                        table.string("password").nullable();
                    })
                    .await?;
                tx.schema()
                    .create("tags", |table| {
                        table.id();
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("post_tag", |table| {
                        table.big_integer("post_id");
                        table.big_integer("tag_id");
                    })
                    .await?;
                tx.schema()
                    .create("notes", |table| {
                        table.id();
                        table.string("body");
                        table.big_integer("author_id");
                    })
                    .await
            })
            .await?;
            for name in ["Rust", "Laravel"] {
                create!(Tag { name }).await?;
            }
            create!(User {
                name: "Clerk",
                email: "clerk@example.com",
                is_clerk: true,
                password: "demo-password"
            })
            .await
        })
        .await?;
    Ok((app, admin, clerk))
}

/// A post written straight to the database.
async fn post(app: &Application, title: &str, slug: &str) -> laravel::Result<Post> {
    app.scope(async || {
        create!(Post {
            title,
            slug,
            password: "old-secret"
        })
        .await
    })
    .await
}

async fn store_takes_the_user_and_a_service(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection).await?;

    app.post("/admin/posts")
        .acting_as(&admin)
        .form([
            ("title", "Hello"),
            ("slug", "hello"),
            ("password", "secret"),
            ("tags[]", "2"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "posts",
        serde_json::json!({ "title": "Hello", "author_id": admin.id, "greeting": "Ahoy" }),
    )
    .await;
    // The links in `sync(..)` are written after the handler.
    app.assert_database_has("post_tag", serde_json::json!({ "post_id": 1, "tag_id": 2 }))
        .await;
    Ok(())
}

async fn each_form_has_the_fields_of_its_input(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection).await?;
    post(&app, "First", "first").await?;

    app.get("/admin/posts/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("name=\"title\"")
        .assert_see("name=\"password\"")
        .assert_dont_see("name=\"summary\"");
    app.get("/admin/posts/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("name=\"title\"")
        .assert_see("name=\"summary\"");

    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([
            ("title", "First"),
            ("slug", "first"),
            ("summary", "Short"),
            ("password", "new-secret"),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "posts",
        serde_json::json!({ "id": 1, "summary": "Short", "password": "new-secret", "greeting": "changed by Demo Admin" }),
    )
    .await;
    Ok(())
}

async fn an_empty_password_keeps_the_old_one(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection).await?;
    post(&app, "First", "first").await?;

    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([
            ("title", "Renamed"),
            ("slug", "first"),
            ("summary", ""),
            ("password", ""),
        ])
        .await
        .assert_redirect();
    app.assert_database_has(
        "posts",
        serde_json::json!({ "id": 1, "title": "Renamed", "password": "old-secret" }),
    )
    .await;
    Ok(())
}

async fn unique_ignores_the_record_on_its_edit_route(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection).await?;
    post(&app, "First", "first").await?;
    post(&app, "Second", "second").await?;

    // Its own slug is no clash.
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "First again"), ("slug", "first")])
        .await
        .assert_redirect();
    app.assert_database_has("posts", serde_json::json!({ "id": 1, "title": "First again" }))
        .await;
    // Another post's is.
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .from("/admin/posts/1/edit")
        .form([("title", "Stolen"), ("slug", "second")])
        .await
        .assert_redirect_back_with_errors(&["slug"]);
    app.assert_database_missing("posts", serde_json::json!({ "title": "Stolen" }))
        .await;
    Ok(())
}

async fn a_failing_handler_saves_nothing(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection).await?;

    app.post("/admin/posts")
        .acting_as(&admin)
        .form([
            ("title", "Fail"),
            ("slug", "fail"),
            ("password", "secret"),
            ("tags[]", "2"),
        ])
        .await
        .assert_status(500);
    app.assert_database_count("posts", 0).await;
    app.assert_database_count("post_tag", 0).await;

    // The failed insert above used up an id on PostgreSQL and MySQL: take the record's own.
    let first = post(&app, "First", "first").await?;
    app.post(&format!("/admin/posts/{}", first.id))
        .acting_as(&admin)
        .form([("title", "Fail"), ("slug", "changed"), ("tags[]", "1")])
        .await
        .assert_status(500);
    app.assert_database_has(
        "posts",
        serde_json::json!({ "id": first.id, "title": "First", "slug": "first" }),
    )
    .await;
    app.assert_database_count("post_tag", 0).await;
    Ok(())
}

async fn invalid_in_a_handler_shows_under_the_field(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection).await?;

    let refused = app
        .post("/admin/posts")
        .acting_as(&admin)
        .from("/admin/posts/create")
        .form([("title", "Taken"), ("slug", "taken"), ("password", "secret")])
        .await;
    refused.assert_redirect_back_with_errors(&["title"]);
    app.assert_database_count("posts", 0).await;
    app.get("/admin/posts/create")
        .acting_as(&admin)
        .with_cookies_from(&refused)
        .await
        .assert_ok()
        .assert_see("nv-field-error")
        .assert_see("Pick another one: this one is reserved.")
        .assert_see("value=\"taken\"");
    Ok(())
}

async fn destroy_deletes_alone_and_among_the_selected(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = blog(connection).await?;
    post(&app, "Keep one", "keep-one").await?;
    post(&app, "Drop one", "drop-one").await?;
    post(&app, "Keep two", "keep-two").await?;

    app.post("/admin/posts/actions/delete")
        .acting_as(&admin)
        .form([("records[]", "1"), ("_confirmed", "1")])
        .await
        .assert_redirect();
    app.assert_database_has(
        "posts",
        serde_json::json!({ "id": 1, "title": "Archived", "summary": "archived by Demo Admin" }),
    )
    .await;

    app.post("/admin/posts/bulk/delete")
        .acting_as(&admin)
        .form([("records[]", "2"), ("records[]", "3"), ("_confirmed", "1")])
        .await
        .assert_redirect();
    app.assert_database_missing("posts", serde_json::json!({ "id": 2 }))
        .await;
    app.assert_database_has("posts", serde_json::json!({ "id": 3, "title": "Archived" }))
        .await;
    Ok(())
}

async fn allowed_decides_in_place_of_a_policy(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = blog(connection).await?;
    app.post("/admin/notes")
        .acting_as(&admin)
        .form([("body", "The admin's")])
        .await
        .assert_redirect();
    app.post("/admin/notes")
        .acting_as(&clerk)
        .form([("body", "The clerk's")])
        .await
        .assert_redirect();
    app.assert_database_has("notes", serde_json::json!({ "id": 2, "author_id": clerk.id }))
        .await;

    // The clerk changes and deletes only their own note.
    app.get("/admin/notes")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_see("The admin's")
        .assert_see("href=\"/admin/notes/2/edit\"")
        .assert_dont_see("href=\"/admin/notes/1/edit\"")
        .assert_see("formaction=\"/admin/notes/actions/delete\" name=\"records[]\" value=\"2\"")
        .assert_dont_see("formaction=\"/admin/notes/actions/delete\" name=\"records[]\" value=\"1\"");
    app.get("/admin/notes/1/edit")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    app.post("/admin/notes/1")
        .acting_as(&clerk)
        .form([("body", "Changed")])
        .await
        .assert_forbidden();
    app.post("/admin/notes/actions/delete")
        .acting_as(&clerk)
        .form([("records[]", "1"), ("_confirmed", "1")])
        .await
        .assert_forbidden();
    app.assert_database_has("notes", serde_json::json!({ "id": 1, "body": "The admin's" }))
        .await;

    // The author may.
    app.post("/admin/notes/1")
        .acting_as(&admin)
        .form([("body", "Changed")])
        .await
        .assert_redirect();
    app.assert_database_has("notes", serde_json::json!({ "id": 1, "body": "Changed" }))
        .await;
    Ok(())
}

on_each_database! {
    store_takes_the_user_and_a_service => "navis_controller_store",
    each_form_has_the_fields_of_its_input => "navis_controller_forms",
    an_empty_password_keeps_the_old_one => "navis_controller_password",
    unique_ignores_the_record_on_its_edit_route => "navis_controller_unique",
    a_failing_handler_saves_nothing => "navis_controller_rollback",
    invalid_in_a_handler_shows_under_the_field => "navis_controller_invalid",
    destroy_deletes_alone_and_among_the_selected => "navis_controller_destroy",
    allowed_decides_in_place_of_a_policy => "navis_controller_allowed",
}

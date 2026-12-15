//! A many-to-many in `sync(..)` is a field of its form: the related records to tick, or to pick
//! in a select with search, asked for as the user types when they are many. The record and its
//! links are saved together or not at all; links to records the user doesn't see stay, and a
//! record the field doesn't offer is refused at the field.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsToMany, create, join_row, model};
use laravel::testing::prelude::*;
use navis::{Form, Resource};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Post {
    pub id: i64,
    pub title: String,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag, PostTag>,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub secret: bool,
}

#[join_row]
pub struct PostTag {
    #[default]
    pub pinned: bool,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    #[validate(required)]
    pub title: String,
    #[fill(skip)]
    #[validate(max_items(60))]
    pub tags: Vec<i64>,
}

/// The form is the generated one: the tags' field comes from the input struct.
pub struct Posts;

#[navis::resource(input = StorePost, sync(tags(join = PostTag)))]
impl Resource for Posts {
    type Model = Post;
}

/// The same posts, whose field offers every tag but Rust, as if it were archived.
pub struct CuratedPosts;

#[navis::resource(input = StorePost, sync(tags(join = PostTag)))]
impl Resource for CuratedPosts {
    type Model = Post;
    const SLUG: Option<&'static str> = Some("curated-posts");

    fn form(form: Form<Post>) -> Form<Post> {
        form.field(Post::title)
            .field(Post::tags)
            .options(|tags: Builder<Tag>| tags.filter(Tag::name.ne("Rust")))
    }
}

/// Admins see the tags; clerks don't.
pub struct TagPolicy;

#[laravel::auth::policy]
impl TagPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _tag: &Tag) -> bool {
        true
    }
    pub fn update(_user: &User, _tag: &Tag) -> bool {
        true
    }
    pub fn delete(_user: &User, _tag: &Tag) -> bool {
        true
    }
}

pub struct Tags;

#[navis::resource(policy = TagPolicy)]
impl Resource for Tags {
    type Model = Tag;

    /// A secret tag is nobody's to see.
    fn query(query: Builder<Tag>, _user: &User) -> Builder<Tag> {
        query.filter(Tag::secret.eq(false))
    }
}

/// A note's labels need who stamped them, which the form doesn't say: linking fails.
#[model]
pub struct Note {
    pub id: i64,
    pub body: String,
    #[belongs_to_many]
    pub labels: BelongsToMany<Label, Stamp>,
}

#[model]
pub struct Label {
    pub id: i64,
    pub name: String,
}

#[join_row(table = "label_note")]
pub struct Stamp {
    pub stamped_by: String,
}

#[laravel::input(fills = Note)]
#[validate(anyone)]
pub struct StoreNote {
    pub body: String,
    #[fill(skip)]
    pub labels: Vec<i64>,
}

pub struct Notes;

#[navis::resource(input = StoreNote, sync(labels(join = Stamp)))]
impl Resource for Notes {
    type Model = Note;

    fn form(form: Form<Note>) -> Form<Note> {
        form.field(Note::body).field(Note::labels).label("Stamped labels")
    }
}

pub struct Labels;

#[navis::resource]
impl Resource for Labels {
    type Model = Label;
}

/// The tables; Rust (1), the secret Plans (2), Laravel (3) and `more` tags after them; "Hello"
/// (1) tagged Rust and Plans; a clerk.
async fn blog(app: &Application, more: i64) -> laravel::Result<User> {
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("posts", |table| {
                    table.id();
                    table.string("title");
                })
                .await?;
            tx.schema()
                .create("tags", |table| {
                    table.id();
                    table.string("name");
                    table.boolean("secret");
                })
                .await?;
            tx.schema()
                .create("post_tag", |table| {
                    table.big_integer("post_id");
                    table.big_integer("tag_id");
                    table.boolean("pinned").default(false);
                })
                .await?;
            tx.schema()
                .create("notes", |table| {
                    table.id();
                    table.string("body");
                })
                .await?;
            tx.schema()
                .create("labels", |table| {
                    table.id();
                    table.string("name");
                })
                .await?;
            tx.schema()
                .create("label_note", |table| {
                    table.big_integer("note_id");
                    table.big_integer("label_id");
                    table.string("stamped_by");
                })
                .await
        })
        .await?;
        for (name, secret) in [("Rust", false), ("Plans", true), ("Laravel", false)] {
            create!(Tag { name, secret }).await?;
        }
        for number in 1..=more {
            create!(Tag {
                name: format!("Topic {number:02}"),
                secret: false
            })
            .await?;
        }
        let post = create!(Post { title: "Hello" }).await?;
        post.tags().attach([1_i64, 2]).await?;
        create!(Label { name: "Urgent" }).await?;
        create!(User {
            name: "Clerk",
            email: "clerk@example.com",
            is_clerk: true,
            password: "demo-password"
        })
        .await
    })
    .await
}

/// The keys of the tags a post links to, in order.
async fn tags_of(app: &Application, post: i64) -> laravel::Result<Vec<i64>> {
    app.scope(async || {
        let post = Post::find(post).await?.expect("the post");
        let mut keys: Vec<i64> = post.tags().query().get().await?.iter().map(|tag| tag.id).collect();
        keys.sort_unstable();
        Ok(keys)
    })
    .await
}

async fn a_new_record_is_saved_with_its_links(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app, 0).await?;
    // Few tags: one box each, the secret one left out.
    let page = app.get("/admin/posts/create").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("name=\"tags[]\" id=\"nv-field-tags-1\" value=\"1\">")
        .assert_see("name=\"tags[]\" id=\"nv-field-tags-3\" value=\"3\">")
        .assert_dont_see("Plans")
        .assert_dont_see("data-pick-url");
    app.post("/admin/posts")
        .acting_as(&admin)
        .form([("title", "New"), ("tags[]", "3"), ("tags[]", "1")])
        .await
        .assert_redirect();
    assert_eq!(tags_of(&app, 2).await?, [1, 3]);
    // The join row's columns take their defaults.
    app.assert_database_has(
        "post_tag",
        serde_json::json!({ "post_id": 2, "tag_id": 3, "pinned": false }),
    )
    .await;
    // None ticked, none linked.
    app.post("/admin/posts")
        .acting_as(&admin)
        .form([("title", "Bare")])
        .await
        .assert_redirect();
    assert!(tags_of(&app, 3).await?.is_empty());
    Ok(())
}

async fn saving_links_exactly_those_picked_and_keeps_the_hidden(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app, 0).await?;
    // Rust is ticked; the secret Plans isn't shown at all.
    let page = app.get("/admin/posts/1/edit").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("id=\"nv-field-tags-1\" value=\"1\" checked")
        .assert_see("id=\"nv-field-tags-3\" value=\"3\">")
        .assert_dont_see("Plans");
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "Hello"), ("tags[]", "3")])
        .await
        .assert_redirect();
    // Rust detached, Laravel attached, the secret tag kept.
    assert_eq!(tags_of(&app, 1).await?, [2, 3]);
    Ok(())
}

/// More records than one query takes are refused under the field, not by the database; one sent
/// many times is one. Sent as JSON: the framework caps the fields of a form.
async fn a_field_takes_only_so_many_records(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app, 0).await?;
    let many: Vec<u32> = (1..=10_001).collect();
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .json(serde_json::json!({ "title": "Hello", "tags": many }))
        .await
        .assert_unprocessable()
        .assert_see("Choose at most 10,000 records.");

    app.post("/admin/posts/1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-dialog-form")
        .json(serde_json::json!({ "title": "Hello", "tags": vec![3; 10_001] }))
        .await
        .assert_dont_see("Choose at most");
    Ok(())
}

async fn a_record_the_field_doesnt_offer_is_refused(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app, 0).await?;
    // A key written another way ("03", "+3") is no key of the panel's.
    for refused in ["2", "999", "rust", "03", "+3"] {
        let sent = app
            .post("/admin/posts/1")
            .acting_as(&admin)
            .from("/admin/posts/1/edit")
            .form([("title", "Renamed"), ("tags[]", "3"), ("tags[]", refused)])
            .await;
        sent.assert_redirect_to("/admin/posts/1/edit");
        app.get("/admin/posts/1/edit")
            .acting_as(&admin)
            .with_cookies_from(&sent)
            .await
            .assert_see("Choose one of the offered records.");
    }
    app.assert_database_has("posts", serde_json::json!({ "id": 1, "title": "Hello" }))
        .await;
    assert_eq!(tags_of(&app, 1).await?, [1, 2]);
    // With the script, the form comes back with the error under the field.
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-dialog-form")
        .form([("title", "Renamed"), ("tags[]", "2")])
        .await
        .assert_status(422)
        .assert_see("Choose one of the offered records.");
    Ok(())
}

async fn a_link_that_fails_saves_nothing(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app, 0).await?;
    app.get("/admin/notes/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Stamped labels")
        .assert_see("name=\"labels[]\" id=\"nv-field-labels-1\" value=\"1\"");
    let sent = app
        .post("/admin/notes")
        .acting_as(&admin)
        .form([("body", "Call back"), ("labels[]", "1")])
        .await;
    assert!(sent.status().is_server_error(), "{}", sent.status());
    app.assert_database_missing("notes", serde_json::json!({ "body": "Call back" }))
        .await;
    // Without links the note is saved.
    app.post("/admin/notes")
        .acting_as(&admin)
        .form([("body", "Call back")])
        .await
        .assert_redirect();
    app.assert_database_has("notes", serde_json::json!({ "body": "Call back" }))
        .await;
    Ok(())
}

async fn many_records_are_asked_for(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app, 55).await?;
    let page = app.get("/admin/posts/1/edit").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("data-pick-url=\"/admin/pick/posts/tags?key=1\"")
        // Its chips stop at the panel's two, the others counted; its list ticks those picked.
        .assert_see("data-chip-values=\"2\"")
        .assert_see("data-more-label=\"Show {count} more\"")
        .assert_see(
            "data-checks-script=\"http://localhost/vendor/navis/vendor/tom-select-checkbox-options-2.7.0.js?id=",
        )
        .assert_see("<option value=\"1\" selected>Rust</option>")
        .assert_dont_see("Topic 01")
        .assert_see("formaction=\"/admin/posts/1/fields/tags/pick\"");
    app.get("/admin/pick/posts/tags?key=1&search=topic")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .await
        .assert_ok()
        .assert_see(">Topic 55</option>")
        .assert_header("Navis-Pick-Next", "2");
    // Without the script: the page's records lead back with one more picked.
    let page = app
        .get("/admin/pick/posts/tags?key=1&search=laravel&back=%2Fadmin%2Fposts%2F1%2Fedit")
        .acting_as(&admin)
        .await;
    page.assert_ok()
        .assert_see("href=\"/admin/posts/1/edit?_picked%5Btags%5D=3\"");
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "Hello"), ("tags[]", "1"), ("tags[]", "40")])
        .await
        .assert_redirect();
    assert_eq!(tags_of(&app, 1).await?, [1, 2, 40]);
    Ok(())
}

async fn who_doesnt_see_the_related_records_changes_no_links(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, _) = app(connection).await?;
    let clerk = blog(&app, 0).await?;
    app.get("/admin/posts/1/edit")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_see("<p class=\"nv-picker-text\" id=\"nv-field-tags\">Rust</p>")
        .assert_dont_see("name=\"tags[]\"");
    app.post("/admin/posts/1")
        .acting_as(&clerk)
        .form([("title", "Renamed"), ("tags[]", "3")])
        .await
        .assert_redirect();
    app.assert_database_has("posts", serde_json::json!({ "id": 1, "title": "Renamed" }))
        .await;
    assert_eq!(tags_of(&app, 1).await?, [1, 2]);
    Ok(())
}

async fn a_field_of_links_costs_the_same_however_many_records(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app, 0).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/posts/1/edit").acting_as(&admin).await.assert_ok();
    // Each save changes a link: Laravel attached, then detached again.
    let count = async |picked: &[(&str, &str)]| {
        let edit = log.count(app.get("/admin/posts/1/edit").acting_as(&admin)).await.1;
        let save = log
            .count(app.post("/admin/posts/1").acting_as(&admin).form(picked.to_vec()))
            .await
            .1;
        (edit, save)
    };
    let (few_edit, few_save) = count(&[("title", "Hello"), ("tags[]", "1"), ("tags[]", "3")]).await;
    app.scope(async || {
        for number in 1..=50 {
            create!(Tag {
                name: format!("Topic {number:02}"),
                secret: false
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let (many_edit, many_save) = count(&[("title", "Hello"), ("tags[]", "1")]).await;
    // The user, the post, its links, the tags offered: how many, then all of them or those
    // picked.
    assert_queries("the edit page with a field of links", &few_edit, &many_edit, 5);
    // The check of the picks, the post, then in one transaction the links hidden, the links
    // now, and the one change.
    assert_queries("saving a field of links", &few_save, &many_save, 7);
    Ok(())
}

/// A link to a record the field's options leave out isn't the field's to change: it isn't
/// shown as picked, and saving keeps it, whether the field offers every record or asks.
async fn a_link_the_field_doesnt_offer_stays(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app, 0).await?;
    app.get("/admin/curated-posts/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("Rust")
        .assert_see("id=\"nv-field-tags-3\" value=\"3\">");
    app.post("/admin/curated-posts/1")
        .acting_as(&admin)
        .form([("title", "Renamed"), ("tags[]", "3")])
        .await
        .assert_redirect();
    assert_eq!(tags_of(&app, 1).await?, [1, 2, 3]);
    // Many: the select holds only the offered links, and they save.
    app.scope(async || {
        for number in 1..=55 {
            create!(Tag {
                name: format!("Topic {number:02}"),
                secret: false
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    app.get("/admin/curated-posts/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("data-pick-url")
        .assert_see("<option value=\"3\" selected>Laravel</option>")
        .assert_dont_see("Rust");
    app.post("/admin/curated-posts/1")
        .acting_as(&admin)
        .form([("title", "Renamed"), ("tags[]", "3"), ("tags[]", "40")])
        .await
        .assert_redirect();
    assert_eq!(tags_of(&app, 1).await?, [1, 2, 3, 40]);
    Ok(())
}

on_each_database! {
    a_new_record_is_saved_with_its_links => "navis_sync_fields_1",
    saving_links_exactly_those_picked_and_keeps_the_hidden => "navis_sync_fields_2",
    a_field_takes_only_so_many_records => "navis_sync_most",
    a_record_the_field_doesnt_offer_is_refused => "navis_sync_fields_3",
    a_link_that_fails_saves_nothing => "navis_sync_fields_4",
    many_records_are_asked_for => "navis_sync_fields_5",
    who_doesnt_see_the_related_records_changes_no_links => "navis_sync_fields_6",
    a_field_of_links_costs_the_same_however_many_records => "navis_sync_fields_7",
    a_link_the_field_doesnt_offer_stays => "navis_sync_fields_8",
}

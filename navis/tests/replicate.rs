//! Replicating a record: the built-in row action, off until a resource lists it, opens the form
//! for a new record filled from the record, and saving it is creating a record like any other.
//! The address of a copy, `url::replicate`, opens it for any resource that creates, and a row
//! action of the application's leads there with `.link(..)`.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::http::UploadedFile;
use laravel::model::{BelongsToMany, CreateBuilder, create, model};
use laravel::testing::prelude::*;
use navis::{Action, Actions, Filled, Form, Operation, PageContext, Permission, Place, Resource, Values, url};
use serde::Serialize;
use support::{User, app, on_each_database};

#[model]
pub struct Item {
    pub id: i64,
    pub name: String,
    pub slug: String,
    pub status: String,
    pub photo: Option<String>,
    pub made_by: Option<i64>,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag>,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[laravel::input(fills = Item)]
#[validate(anyone)]
pub struct ItemInput {
    #[validate(required)]
    pub name: String,
    #[validate(required, unique(Item::slug))]
    pub slug: String,
    #[validate(required)]
    pub status: String,
    #[fill(skip)]
    pub photo: Option<UploadedFile>,
    #[fill(skip)]
    pub tags: Vec<i64>,
}

pub struct Items;

#[navis::resource(files(photo), sync(tags))]
impl Resource for Items {
    type Model = Item;

    fn form(form: Form<Item>) -> Form<Item> {
        form.create_in(Place::Modal).field(Item::name).suffix_action(
            Action::new("Suggest")
                .run_form(async |_: Option<Item>, _: Values<Item>| Ok(Filled::set(Item::name, "Suggested"))),
        )
    }

    fn actions(actions: Actions<Item>) -> Actions<Item> {
        actions.row(Action::replicate().except([Item::slug]).on_record())
    }

    /// A new item starts as a draft with a slug of its own.
    async fn create(_cx: PageContext<User>) -> navis::Result<impl Serialize> {
        Ok(serde_json::json!({ "status": "draft", "slug": "new-item" }))
    }

    async fn store(cx: PageContext<User>, _input: &ItemInput, create: CreateBuilder<Item>) -> navis::Result<Item> {
        create.set(Item::made_by, cx.user().id).await
    }

    /// Admins create items; clerks only look.
    async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Item>) -> bool {
        match operation {
            Operation::Create | Operation::Update(_) | Operation::Delete(_) => cx.user().is_admin,
            Operation::ViewAny | Operation::View(_) => true,
        }
    }
}

/// The same items, copied by an action of the application's own.
pub struct Pieces;

#[navis::resource(files(photo), sync(tags))]
impl Resource for Pieces {
    type Model = Item;

    fn actions(actions: Actions<Item>) -> Actions<Item> {
        actions.row(
            Action::new("copy")
                .permission(Permission::Replicate)
                .link(|item: &Item| url::replicate::<Pieces>(item).except([Item::slug])),
        )
    }

    async fn store(_cx: PageContext<User>, _input: &ItemInput, create: CreateBuilder<Item>) -> navis::Result<Item> {
        create.await
    }

    async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Item>) -> bool {
        match operation {
            Operation::Create | Operation::Update(_) | Operation::Delete(_) => cx.user().is_admin,
            Operation::ViewAny | Operation::View(_) => true,
        }
    }
}

pub struct Tags;

#[navis::resource]
impl Resource for Tags {
    type Model = Tag;
}

/// The application, its tables, an item with a photo and the tag Laravel, and a clerk.
async fn shop(connection: ConnectionConfig) -> laravel::Result<(Application, User, User)> {
    let (app, admin, _) = app(connection).await?;
    let clerk = app
        .scope(async || {
            laravel::db::transaction(async |tx| {
                tx.schema()
                    .create("items", |table| {
                        table.id();
                        table.string("name");
                        table.string("slug").unique();
                        table.string("status");
                        table.string("photo").nullable();
                        table.big_integer("made_by").nullable();
                    })
                    .await?;
                tx.schema()
                    .create("tags", |table| {
                        table.id();
                        table.string("name");
                    })
                    .await?;
                tx.schema()
                    .create("item_tag", |table| {
                        table.big_integer("item_id");
                        table.big_integer("tag_id");
                    })
                    .await
            })
            .await?;
            for name in ["Rust", "Laravel"] {
                create!(Tag { name }).await?;
            }
            let item = create!(Item {
                name: "Brass hook",
                slug: "brass-hook",
                status: "active",
                photo: "items/old-photo.png",
            })
            .await?;
            item.tags().attach([2_i64]).await?;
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

async fn replicate_opens_a_filled_form_for_a_new_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;

    // Offered on the row and on the record's form, with its label and copy icon.
    app.get("/admin/items")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("formaction=\"/admin/items/actions/replicate\"")
        .assert_see("Duplicate")
        .assert_dont_see("Replicate");
    app.get("/admin/items")
        .acting_as(&admin)
        .header("accept-language", "uk")
        .await
        .assert_ok()
        .assert_see("Дублювати");
    app.get("/admin/items/1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("/admin/items/actions/replicate");

    // Run, it goes to the form for a new record, which copies this one.
    app.post("/admin/items/actions/replicate")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", "/admin/items")])
        .await
        .assert_redirect_to("/admin/items/create?replicate=1&except=slug&back=%2Fadmin%2Fitems");
    // From the script, the form opens in its dialog, over the table.
    app.post("/admin/items/actions/replicate")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-overlay")
        .form([("records[]", "1"), ("back", "/admin/items")])
        .await
        .assert_ok()
        .assert_header_contains("hx-location", "\"target\":\"#nv-overlay\"")
        .assert_header_contains("hx-location", "\"push\":\"false\"");

    app.get("/admin/items/create?replicate=1&except=slug")
        .acting_as(&admin)
        .await
        .assert_ok()
        // Sent as a new record, through the store.
        .assert_see("action=\"/admin/items\"")
        .assert_see("value=\"Brass hook\"")
        // The record's values win over what `create` starts a new record with...
        .assert_see("value=\"active\"")
        .assert_dont_see("value=\"draft\"")
        // ...but a column left out of the copy starts as a new record does.
        .assert_see("value=\"new-item\"")
        .assert_dont_see("value=\"brass-hook\"")
        // A copy never shares the record's files.
        .assert_dont_see("old-photo")
        // It starts with the record's links.
        .assert_see("value=\"2\" checked");
    // Without `except` the copy keeps every column; the store's input still checks them.
    app.get("/admin/items/create?replicate=1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("value=\"brass-hook\"");
    // In a dialog too.
    app.get("/admin/items/create?replicate=1")
        .acting_as(&admin)
        .header("hx-request", "true")
        .header("hx-target", "nv-overlay")
        .await
        .assert_ok()
        .assert_see("id=\"nv-dialog-form\"")
        .assert_see("value=\"Brass hook\"");
    Ok(())
}

async fn a_copy_is_saved_as_a_new_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;

    // Its slug must be unique, as the store's input says: under the field.
    app.post("/admin/items")
        .acting_as(&admin)
        .from("/admin/items/create?replicate=1")
        .form([
            ("name", "Brass hook"),
            ("slug", "brass-hook"),
            ("status", "active"),
            ("tags[]", "2"),
        ])
        .await
        .assert_redirect_back_with_errors(&["slug"]);
    app.post("/admin/items")
        .acting_as(&admin)
        .form([
            ("name", "Brass hook"),
            ("slug", "brass-hook-2"),
            ("status", "active"),
            ("tags[]", "2"),
        ])
        .await
        .assert_redirect_to("/admin/items");
    app.assert_database_has(
        "items",
        serde_json::json!({ "id": 2, "slug": "brass-hook-2", "made_by": admin.id, "photo": null }),
    )
    .await;
    app.assert_database_has("item_tag", serde_json::json!({ "item_id": 2, "tag_id": 2 }))
        .await;
    Ok(())
}

async fn replicate_asks_who_may(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;

    // A clerk may see the item, not create one: no button, and the form refuses.
    app.get("/admin/items")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_dont_see("/admin/items/actions/replicate");
    app.get("/admin/items/create?replicate=1")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    // A record that isn't there, or a resource that doesn't replicate, has nothing to copy.
    app.get("/admin/items/create?replicate=99")
        .acting_as(&admin)
        .await
        .assert_not_found();
    app.get("/admin/tags/create?replicate=1")
        .acting_as(&admin)
        .await
        .assert_not_found();
    Ok(())
}

async fn a_link_leads_to_a_copy(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, clerk) = shop(connection).await?;

    // The application's action leads to the address of the copy, where the policy allows it.
    app.get("/admin/pieces")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("formaction=\"/admin/pieces/actions/copy\"");
    app.post("/admin/pieces/actions/copy")
        .acting_as(&admin)
        .form([("records[]", "1"), ("back", "/admin/pieces")])
        .await
        .assert_redirect_to("/admin/pieces/create?replicate=1&except=slug");
    // The copy opens though the resource lists no `Action::replicate()`.
    app.get("/admin/pieces/create?replicate=1&except=slug")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("value=\"Brass hook\"")
        .assert_dont_see("value=\"brass-hook\"");
    // A clerk may not create: no button, the action refuses, and so does the form.
    app.get("/admin/pieces")
        .acting_as(&clerk)
        .await
        .assert_ok()
        .assert_dont_see("/admin/pieces/actions/copy");
    app.post("/admin/pieces/actions/copy")
        .acting_as(&clerk)
        .form([("records[]", "1"), ("back", "/admin/pieces")])
        .await
        .assert_forbidden();
    app.get("/admin/pieces/create?replicate=1")
        .acting_as(&clerk)
        .await
        .assert_forbidden();
    Ok(())
}

/// A field's action in a copy's form draws it again still the copy of that record.
async fn a_fields_action_keeps_the_copy(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = shop(connection).await?;
    let sent = [("name", "Brass hook"), ("status", "active"), ("_replicate", "1")];
    app.post("/admin/items/fields/name/suggest")
        .acting_as(&admin)
        .header("hx-request", "true")
        .form(sent)
        .await
        .assert_ok()
        .assert_see("value=\"Suggested\"")
        .assert_see("name=\"_replicate\" value=\"1\"");
    let sent = app
        .post("/admin/items/fields/name/suggest")
        .acting_as(&admin)
        .form(sent)
        .await;
    sent.assert_redirect_to("/admin/items/create?replicate=1");
    app.get("/admin/items/create?replicate=1")
        .acting_as(&admin)
        .with_cookies_from(&sent)
        .await
        .assert_ok()
        .assert_see("value=\"Suggested\"");
    Ok(())
}

on_each_database! {
    a_fields_action_keeps_the_copy => "navis_replicate_field_action",
    a_link_leads_to_a_copy => "navis_replicate_link",
    replicate_opens_a_filled_form_for_a_new_record => "navis_replicate_form",
    a_copy_is_saved_as_a_new_record => "navis_replicate_save",
    replicate_asks_who_may => "navis_replicate_allowed",
}

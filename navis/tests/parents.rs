//! A handler opened from a related list takes the list's record as its `Parent`, read through the
//! parent's resource as its own page reads it: its `fn query` and its policy. A `via` that names a
//! parent the user can't see, one the policy keeps from them, or a list the record isn't in, is
//! refused, never a parent quietly missing. A copy's `create` and `store` take the record copied.
mod support;

use laravel::db::Builder;
use laravel::model::{BelongsTo, CreateBuilder, HasMany, UpdateBuilder, create, model};
use laravel::testing::prelude::*;
use navis::{
    Action, Actions, Done, Operation, Original, PageContext, Parent, Permission, Place, RecordContext, Relations,
    Resource,
};
use serde::Serialize;
use support::{User, app, sqlite};

#[model]
pub struct Author {
    pub id: i64,
    pub name: String,
    /// Seen by admins only.
    #[default]
    pub private: bool,
    #[has_many]
    pub posts: HasMany<Post>,
    /// The same posts, listed again under another name.
    #[has_many(foreign_key = "author_id")]
    pub drafts: HasMany<Post>,
}

#[model]
pub struct Post {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    #[default]
    pub note: String,
    #[belongs_to]
    pub author: BelongsTo<Author>,
}

#[laravel::input(fills = Author)]
#[validate(anyone)]
pub struct StoreAuthor {
    #[validate(required)]
    pub name: String,
}

/// Authors: a clerk sees the public ones; nobody may read or change "Locked".
pub struct Authors;

#[navis::resource(input = StoreAuthor, relations(posts, drafts))]
impl Resource for Authors {
    type Model = Author;

    fn query(query: Builder<Author>, user: &User) -> Builder<Author> {
        if user.is_admin {
            query
        } else {
            query.filter(Author::private.eq(false))
        }
    }

    fn relations(relations: Relations<Author>) -> Relations<Author> {
        relations.list(Author::posts).list(Author::drafts)
    }

    async fn allowed(_cx: &PageContext<User>, operation: Operation<'_, Author>) -> bool {
        match operation {
            Operation::View(author) | Operation::Update(author) | Operation::Delete(author) => author.name != "Locked",
            Operation::ViewAny | Operation::Create => true,
        }
    }
}

/// What "Comment" asks.
#[laravel::input]
#[validate(anyone)]
pub struct Comment {
    #[validate(required)]
    pub text: String,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    pub author_id: i64,
    #[validate(required)]
    pub title: String,
}

/// Posts, whose handlers say which author's list they were opened from; a clerk doesn't see
/// "Hidden".
pub struct Posts;

#[navis::resource(relations(author))]
impl Resource for Posts {
    type Model = Post;

    fn query(query: Builder<Post>, user: &User) -> Builder<Post> {
        if user.is_admin {
            query
        } else {
            query.filter(Post::title.ne("Hidden"))
        }
    }

    fn actions(actions: Actions<Post>) -> Actions<Post> {
        actions
            .row(Action::replicate())
            .row(
                Action::new("Stamp")
                    // An action's `allowed` is asked as the action is allowed: changing the record.
                    .allowed(|cx: &RecordContext<User, Post>| matches!(cx.operation(), Operation::Update(_)))
                    .run(async |cx: RecordContext<User, Post>, author: Parent<Author>| {
                        let through = if author.lists(Author::posts) { "posts" } else { "drafts" };
                        let note = format!("{} by {} in {through}", doing(cx.operation()), author.name);
                        cx.into_record().update().note(note).await?;
                        Ok(Done::notice("Stamped"))
                    }),
            )
            .row(
                Action::new("Shred")
                    .permission(Permission::Delete)
                    .allowed(|cx: &RecordContext<User, Post>| matches!(cx.operation(), Operation::Delete(_)))
                    .run(async |cx: RecordContext<User, Post>| {
                        let note = doing(cx.operation()).to_owned();
                        cx.into_record().update().note(note).await?;
                        Ok(Done::notice("Shredded"))
                    }),
            )
            .bulk(
                Action::new("Sign").run_many(async |author: Option<Parent<Author>>, posts: Vec<Post>| {
                    let by = author.map_or_else(|| "nobody".to_owned(), |author| author.into_record().name);
                    for mut post in posts {
                        post.update().note(format!("signed under {by}")).await?;
                    }
                    Ok(Done::notice("Signed"))
                }),
            )
            .bulk(
                Action::new("Comment")
                    .run_many(
                        async |author: Option<Parent<Author>>, posts: Vec<Post>, input: Comment| {
                            let by = author.map_or_else(|| "nobody".to_owned(), |author| author.into_record().name);
                            for mut post in posts {
                                post.update().note(format!("{} under {by}", input.text)).await?;
                            }
                            Ok(Done::notice("Commented"))
                        },
                    )
                    .open_in(Place::Page),
            )
    }

    async fn create(_cx: PageContext<User>, author: Option<Parent<Author>>) -> navis::Result<impl Serialize> {
        let title = author.map(|author| format!("By {}", author.name));
        Ok(serde_json::json!({ "title": title }))
    }

    async fn edit(cx: RecordContext<User, Post>, author: Option<Parent<Author>>) -> navis::Result<impl Serialize> {
        let title = match author {
            Some(author) => format!("{} of {}", cx.record().title, author.name),
            None => cx.record().title.clone(),
        };
        Ok(serde_json::json!({ "title": title }))
    }

    async fn store(
        _cx: PageContext<User>,
        author: Option<Parent<Author>>,
        original: Option<Original<Post>>,
        _input: &StorePost,
        create: CreateBuilder<Post>,
    ) -> navis::Result<Post> {
        let from = author.map_or_else(|| "alone".to_owned(), |author| format!("under {}", author.name));
        let copied = original
            .map(|original| format!(", a copy of {}", original.title))
            .unwrap_or_default();
        create.set(Post::note, format!("{from}{copied}")).await
    }

    async fn update(
        cx: RecordContext<User, Post>,
        author: Parent<Author>,
        _input: &StorePost,
        update: UpdateBuilder<'_, Post>,
    ) -> navis::Result<()> {
        let note = format!("{} under {}", doing(cx.operation()), author.name);
        update.set(Post::note, note).await
    }
}

/// What a request did to its record, as its context says.
fn doing(operation: Operation<'_, Post>) -> &'static str {
    match operation {
        Operation::View(_) => "view",
        Operation::Update(_) => "update",
        Operation::Delete(_) => "delete",
        Operation::ViewAny | Operation::Create => "none",
    }
}

/// Ann (1), public, with "Ann one" (1); Bob (2), private, with "Bob one" (2); Locked (3) with
/// "Locked one" (3); Ann's "Hidden" (4); and a clerk, who sees neither Bob nor "Hidden".
async fn blog(app: &Application) -> laravel::Result<User> {
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("authors", |table| {
                    table.id();
                    table.string("name");
                    table.boolean("private").default(false);
                })
                .await?;
            tx.schema()
                .create("posts", |table| {
                    table.id();
                    table.big_integer("author_id");
                    table.string("title");
                    table.string("note").default("");
                })
                .await
        })
        .await?;
        for (name, private) in [("Ann", false), ("Bob", true), ("Locked", false)] {
            let author = create!(Author { name, private }).await?;
            create!(Post {
                author_id: author.id,
                title: format!("{name} one")
            })
            .await?;
        }
        create!(Post {
            author_id: 1,
            title: "Hidden"
        })
        .await?;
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

/// The note of the post with this key.
async fn note(app: &Application, id: i64) -> laravel::Result<String> {
    app.scope(async || Ok(Post::find(id).await?.map(|post| post.note).unwrap_or_default()))
        .await
}

#[tokio::test]
async fn a_new_record_from_a_list_takes_its_parent() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    // The form starts from the parent, and sends the list along.
    app.get("/admin/posts/create?via=authors%2F1%2Fposts")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("value=\"By Ann\"")
        .assert_see("name=\"_via\" value=\"authors/1/posts\"");
    app.get("/admin/posts/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("By Ann");

    app.post("/admin/posts")
        .acting_as(&admin)
        .form([("title", "Ann two"), ("author_id", "1"), ("_via", "authors/1/posts")])
        .await
        .assert_redirect();
    assert_eq!(note(&app, 5).await?, "under Ann");
    app.post("/admin/posts")
        .acting_as(&admin)
        .form([("title", "Nobody's"), ("author_id", "1")])
        .await
        .assert_redirect();
    assert_eq!(note(&app, 6).await?, "alone");
    Ok(())
}

#[tokio::test]
async fn a_parent_out_of_the_users_scope_is_never_reached() -> laravel::Result<()> {
    let (app, _, _) = app(sqlite()).await?;
    let clerk = blog(&app).await?;
    let hidden = "authors/2/posts";
    // Bob is private: whatever handler is asked, his list is a 404 for the clerk, though his post
    // is one the clerk sees.
    app.get("/admin/posts/create?via=authors%2F2%2Fposts")
        .acting_as(&clerk)
        .await
        .assert_not_found();
    app.post("/admin/posts")
        .acting_as(&clerk)
        .form([("title", "Sneaky"), ("author_id", "2"), ("_via", hidden)])
        .await
        .assert_not_found();
    app.get("/admin/posts/2/edit?via=authors%2F2%2Fposts")
        .acting_as(&clerk)
        .await
        .assert_not_found();
    app.post("/admin/posts/2")
        .acting_as(&clerk)
        .form([("title", "Bob one"), ("author_id", "2"), ("_via", hidden)])
        .await
        .assert_not_found();
    app.post("/admin/posts/actions/stamp")
        .acting_as(&clerk)
        .form([("records[]", "2"), ("_via", hidden)])
        .await
        .assert_not_found();
    app.post("/admin/posts/bulk/sign")
        .acting_as(&clerk)
        .form([("records[]", "2"), ("_via", hidden)])
        .await
        .assert_not_found();
    assert_eq!(note(&app, 2).await?, "");
    // Neither does a parent that isn't there, nor a list the parent doesn't have.
    for via in ["authors/9/posts", "authors/1/comments", "authors/1", "nobody/1/posts"] {
        app.post("/admin/posts/actions/stamp")
            .acting_as(&clerk)
            .form([("records[]", "1"), ("_via", via)])
            .await
            .assert_not_found();
    }
    assert_eq!(note(&app, 1).await?, "");
    Ok(())
}

/// The form of an action sent from a related list on its record's page still knows the record.
#[tokio::test]
async fn an_actions_form_keeps_the_list_it_was_opened_from() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    let opened = app
        .post("/admin/posts/bulk/comment")
        .acting_as(&admin)
        .form([
            ("records[]", "1"),
            ("_via", "authors/1/posts"),
            ("back", "/admin/authors/1/edit"),
        ])
        .await;
    let address = opened.header("location").unwrap_or_default().to_owned();
    app.get(&address)
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see(r#"name="_via" value="authors/1/posts""#);
    let form = [
        ("records[]", "1"),
        ("_via", "authors/1/posts"),
        ("back", "/admin/authors/1/edit"),
        ("_run", "1"),
        ("text", ""),
    ];
    app.post("/admin/posts/bulk/comment")
        .acting_as(&admin)
        .form(form)
        .await
        .assert_status(422)
        .assert_see(r#"name="_via" value="authors/1/posts""#);
    Ok(())
}

#[tokio::test]
async fn a_parent_the_policy_keeps_from_the_user_is_forbidden() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    let locked = "authors/3/posts";
    app.post("/admin/posts/actions/stamp")
        .acting_as(&admin)
        .form([("records[]", "3"), ("_via", locked)])
        .await
        .assert_forbidden();
    app.post("/admin/posts")
        .acting_as(&admin)
        .form([("title", "Locked two"), ("author_id", "3"), ("_via", locked)])
        .await
        .assert_forbidden();
    assert_eq!(note(&app, 3).await?, "");
    Ok(())
}

#[tokio::test]
async fn a_record_outside_the_named_list_is_not_found() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    // "Ann one" isn't among Bob's posts, which the admin may see.
    let bob = "authors/2/posts";
    app.post("/admin/posts/actions/stamp")
        .acting_as(&admin)
        .form([("records[]", "1"), ("_via", bob)])
        .await
        .assert_not_found();
    app.post("/admin/posts/bulk/sign")
        .acting_as(&admin)
        .form([("records[]", "1"), ("records[]", "2"), ("_via", bob)])
        .await
        .assert_not_found();
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "Ann one"), ("author_id", "1"), ("_via", bob)])
        .await
        .assert_not_found();
    assert_eq!(note(&app, 1).await?, "");
    assert_eq!(note(&app, 2).await?, "");
    Ok(())
}

#[tokio::test]
async fn handlers_take_the_parent_of_the_list_they_were_opened_from() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let clerk = blog(&app).await?;
    // From Ann's posts, and from the same posts listed as her drafts: `lists` tells them apart.
    app.post("/admin/posts/actions/stamp")
        .acting_as(&clerk)
        .form([("records[]", "1"), ("_via", "authors/1/posts")])
        .await
        .assert_redirect();
    assert_eq!(note(&app, 1).await?, "update by Ann in posts");
    app.post("/admin/posts/actions/stamp")
        .acting_as(&clerk)
        .form([("records[]", "1"), ("back", "/admin/related/authors/1/drafts")])
        .await
        .assert_redirect();
    assert_eq!(note(&app, 1).await?, "update by Ann in drafts");
    // A closure that must have a parent is a 404 from the table.
    app.post("/admin/posts/actions/stamp")
        .acting_as(&clerk)
        .form([("records[]", "1")])
        .await
        .assert_not_found();
    // One that may have one runs without.
    app.post("/admin/posts/bulk/sign")
        .acting_as(&admin)
        .form([("records[]", "1"), ("records[]", "2")])
        .await
        .assert_redirect();
    assert_eq!(note(&app, 2).await?, "signed under nobody");
    app.post("/admin/posts/bulk/sign")
        .acting_as(&admin)
        .form([("records[]", "2"), ("_via", "authors/2/posts")])
        .await
        .assert_redirect();
    assert_eq!(note(&app, 2).await?, "signed under Bob");
    // The form starts from the parent, and saving it takes the parent again.
    app.get("/admin/posts/1/edit?via=authors%2F1%2Fposts")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("value=\"Ann one of Ann\"");
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "Ann one"), ("author_id", "1"), ("_via", "authors/1/posts")])
        .await
        .assert_redirect();
    assert_eq!(note(&app, 1).await?, "update under Ann");
    // An `update` that must have a parent is a 404 from the table.
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "Ann one"), ("author_id", "1")])
        .await
        .assert_not_found();
    Ok(())
}

#[tokio::test]
async fn a_row_action_allowed_as_deleting_says_so() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    app.post("/admin/posts/actions/shred")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_redirect();
    assert_eq!(note(&app, 1).await?, "delete");
    Ok(())
}

#[tokio::test]
async fn a_related_list_names_itself_to_what_its_rows_open_and_send() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let clerk = blog(&app).await?;
    let page = app.get("/admin/authors/1/edit").acting_as(&admin).await;
    page.assert_ok();
    let html = page.text();
    // A list that takes nothing away names itself to its rows' pages all the same.
    assert!(
        html.contains("href=\"/admin/posts/1/edit?via=authors%2F1%2Fposts\""),
        "{html}"
    );
    // Its actions send it, even drawn under the record's form.
    assert!(html.contains("name=\"_via\" value=\"authors/1/posts\""), "{html}");
    // A record's page opened with a `via` that leads nowhere for this user is still the page.
    app.get("/admin/posts/1?via=authors%2F2%2Fposts")
        .acting_as(&clerk)
        .await
        .assert_ok();
    Ok(())
}

#[tokio::test]
async fn a_copy_takes_the_record_it_copies() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    let clerk = blog(&app).await?;
    app.get("/admin/posts/create?replicate=1")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("name=\"_replicate\" value=\"1\"");
    app.post("/admin/posts")
        .acting_as(&admin)
        .form([("title", "Ann again"), ("author_id", "1"), ("_replicate", "1")])
        .await
        .assert_redirect();
    assert_eq!(note(&app, 5).await?, "alone, a copy of Ann one");
    // A record the user doesn't see is no copy's source, on the form or on saving it.
    app.get("/admin/posts/create?replicate=4")
        .acting_as(&clerk)
        .await
        .assert_not_found();
    app.post("/admin/posts")
        .acting_as(&clerk)
        .form([("title", "Copy"), ("author_id", "1"), ("_replicate", "4")])
        .await
        .assert_not_found();
    Ok(())
}

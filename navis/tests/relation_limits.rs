//! A related list without delete, or read only, takes those away from what its rows open too: the
//! record's own page and dialog, and its form, opened from the list, offer no Delete (and, read
//! only, no Edit), nor an action allowed as deleting is; and what is sent from them can't delete
//! or change the record.
mod support;

use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{
    Action, Actions, AfterSave, Done, Filled, Form, InputForm, Page, Permission, RecordContext, Relations, Resource,
    Values,
};
use support::{User, app, sqlite};

#[model]
pub struct Author {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub posts: HasMany<Post>,
    /// The same posts, shown only.
    #[has_many(foreign_key = "author_id")]
    pub shown: HasMany<Post>,
}

#[model]
pub struct Post {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    #[belongs_to]
    pub author: BelongsTo<Author>,
}

#[laravel::input(fills = Author)]
#[validate(anyone)]
pub struct StoreAuthor {
    #[validate(required)]
    pub name: String,
}

/// Authors, their posts in a list without delete and again in a list that only shows them.
pub struct Authors;

#[navis::resource(input = StoreAuthor, relations(posts, shown))]
impl Resource for Authors {
    type Model = Author;

    fn relations(relations: Relations<Author>) -> Relations<Author> {
        relations
            .list(Author::posts)
            .without_delete()
            .list(Author::shown)
            .read_only()
    }
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    pub author_id: i64,
    #[validate(required)]
    pub title: String,
}

/// Posts, with an action allowed as deleting is, offered on the record too, and one that fills
/// the title.
pub struct Posts;

#[navis::resource(input = StorePost, relations(author))]
impl Resource for Posts {
    type Model = Post;

    fn form(form: Form<Post>) -> Form<Post> {
        form.after_create(AfterSave::View)
            .after_update(AfterSave::View)
            .field(Post::title)
            .suffix_action(
                Action::new("Suggest")
                    .run_form(async |_: Option<Post>, _: Values<Post>| Ok(Filled::set(Post::title, "Suggested"))),
            )
    }

    fn actions(actions: Actions<Post>) -> Actions<Post> {
        actions.row(
            Action::new("Shred")
                .permission(Permission::Delete)
                .on_record()
                .run(async |_: RecordContext<User, Post>| Ok(Done::notice("Shredded"))),
        )
    }
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Remark {
    #[validate(required)]
    pub text: String,
}

/// A post's own page, with a form.
#[navis::page(resource = Posts, slug = "remarks", label = "Remarks")]
async fn remarks(cx: RecordContext<User, Post>) -> navis::Result<Page> {
    Ok(Page::new(format!("Remarks on {}", cx.record().title)).add(InputForm::new().run(remark).field(Remark::text)))
}

async fn remark(_cx: RecordContext<User, Post>, _remark: Remark) -> navis::Result<Done> {
    Ok(Done::notice("Noted"))
}

/// Ann (1) with "Ann one" (1).
async fn blog(app: &Application) -> laravel::Result<()> {
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("authors", |table| {
                    table.id();
                    table.string("name");
                })
                .await?;
            tx.schema()
                .create("posts", |table| {
                    table.id();
                    table.big_integer("author_id");
                    table.string("title");
                })
                .await
        })
        .await?;
        create!(Author { name: "Ann" }).await?;
        create!(Post {
            author_id: 1,
            title: "Ann one"
        })
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await
}

/// The part of a page that is the related list `relation`.
fn list(page: &TestResponse, relation: &str) -> String {
    let text = page.text();
    let start = text
        .find(&format!("id=\"nv-related-{relation}\""))
        .unwrap_or_else(|| panic!("no list of {relation} in {text}"));
    let rest = &text[start..];
    let end = rest.find("</section>").unwrap_or(rest.len());
    rest[..end].to_owned()
}

const POSTS: &str = "via=authors%2F1%2Fposts";
const SHOWN: &str = "via=authors%2F1%2Fshown";

async fn get(app: &Application, admin: &User, url: &str, dialog: bool) -> String {
    let mut request = app.get(url).acting_as(admin);
    if dialog {
        request = request.header("HX-Request", "true").header("HX-Target", "nv-overlay");
    }
    request.await.assert_ok().text()
}

#[tokio::test]
async fn a_list_without_delete_hides_what_deletes_from_its_rows() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    let page = app.get("/admin/authors/1/edit").acting_as(&admin).await;
    page.assert_ok();
    let posts = list(&page, "posts");
    // The rows lead to their record saying which list they are in; nothing there deletes.
    assert!(posts.contains(&format!("href=\"/admin/posts/1?{POSTS}\"")), "{posts}");
    assert!(
        posts.contains(&format!("href=\"/admin/posts/1/edit?{POSTS}\"")),
        "{posts}"
    );
    assert!(!posts.contains("/admin/posts/actions/shred"), "{posts}");
    assert!(!posts.contains("/admin/posts/actions/delete"), "{posts}");
    // Read only: no form, and nothing deletes either.
    let page = app.get("/admin/authors/1/edit?related=shown").acting_as(&admin).await;
    page.assert_ok();
    let shown = list(&page, "shown");
    assert!(shown.contains(&format!("href=\"/admin/posts/1?{SHOWN}\"")), "{shown}");
    assert!(!shown.contains("/admin/posts/1/edit"), "{shown}");
    assert!(!shown.contains("/admin/posts/actions/shred"), "{shown}");
    Ok(())
}

#[tokio::test]
async fn a_record_opened_from_the_list_keeps_its_limits() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    for dialog in [false, true] {
        // A dialog's forms have ids of their own.
        let delete_form = if dialog {
            "nv-dialog-delete-record"
        } else {
            "nv-delete-record"
        };
        // On its own, the record offers everything.
        let html = get(&app, &admin, "/admin/posts/1", dialog).await;
        assert!(html.contains(&format!("id=\"{delete_form}\"")), "{dialog}");
        assert!(html.contains("/admin/posts/actions/shred"), "{dialog}");
        assert!(html.contains("href=\"/admin/posts/1/edit\""), "{dialog}");

        // From the list without delete: Edit, still in that list, but nothing that deletes.
        let html = get(&app, &admin, &format!("/admin/posts/1?{POSTS}"), dialog).await;
        assert!(!html.contains(delete_form), "{dialog}");
        assert!(!html.contains("/admin/posts/actions/shred"), "{dialog}");
        assert!(
            html.contains(&format!("href=\"/admin/posts/1/edit?{POSTS}\"")),
            "{dialog}"
        );

        // Its form, the same.
        let html = get(&app, &admin, &format!("/admin/posts/1/edit?{POSTS}"), dialog).await;
        assert!(!html.contains(delete_form), "{dialog}");
        assert!(!html.contains("/admin/posts/actions/shred"), "{dialog}");
        assert!(html.contains("name=\"_via\" value=\"authors/1/posts\""), "{dialog}");

        // The form's own page, which its dialog names to what is sent from it, is in the list too.
        let page = format!("\"Navis-Page\":\"/admin/posts/1/edit?{POSTS}\"");
        assert_eq!(html.contains(&page), dialog, "{html}");

        // From the read-only list: no Edit, no Delete, and no form.
        let html = get(&app, &admin, &format!("/admin/posts/1?{SHOWN}"), dialog).await;
        assert!(!html.contains("/admin/posts/1/edit"), "{dialog}");
        assert!(!html.contains(delete_form), "{dialog}");
    }
    app.get(format!("/admin/posts/1/edit?{SHOWN}"))
        .acting_as(&admin)
        .await
        .assert_forbidden();
    Ok(())
}

/// A form in a dialog that comes back with what is wrong is still in the list.
#[tokio::test]
async fn a_dialog_sent_back_stays_in_the_list() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    for (url, page) in [
        ("/admin/posts/1", "/admin/posts/1/edit"),
        ("/admin/posts", "/admin/posts/create"),
    ] {
        app.post(url)
            .acting_as(&admin)
            .header("HX-Request", "true")
            .header("HX-Target", "nv-dialog-form")
            .form([("_via", "authors/1/posts"), ("author_id", "1"), ("title", "")])
            .await
            .assert_unprocessable()
            .assert_see("name=\"_via\" value=\"authors/1/posts\"")
            .assert_see(&format!("\"Navis-Page\":\"{page}?{POSTS}\""));
    }
    Ok(())
}

/// A field's action run by the script draws the form again, still in the list.
#[tokio::test]
async fn a_fields_action_keeps_the_form_in_the_list() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    for (form, page) in [("nv-page-form", false), ("nv-dialog-form", true)] {
        let html = app
            .post("/admin/posts/fields/title/suggest")
            .acting_as(&admin)
            .header("HX-Request", "true")
            .header("HX-Target", form)
            .form([("_via", "authors/1/posts"), ("author_id", "7"), ("title", "")])
            .await
            .assert_ok()
            .text();
        assert!(html.contains("value=\"Suggested\""), "{html}");
        assert!(html.contains("name=\"_via\" value=\"authors/1/posts\""), "{html}");
        // The new post's author stays the list's, shown and not asked.
        assert!(
            html.contains("<p class=\"nv-picker-text\" id=\"nv-field-author_id\">Ann</p>"),
            "{html}"
        );
        assert!(!html.contains("_another"), "{html}");
        let named = html.contains(&format!("\"Navis-Page\":\"/admin/posts/create?{POSTS}\""));
        assert_eq!(named, page, "{html}");
    }
    Ok(())
}

/// A form that goes to the record once saved opens it in the list it was opened from, so the
/// list's limits hold there too.
#[tokio::test]
async fn a_saved_record_opens_in_the_list() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    for (url, page) in [("/admin/posts/1", "/admin/posts/1"), ("/admin/posts", "/admin/posts/2")] {
        let sent = app
            .post(url)
            .acting_as(&admin)
            .form([("_via", "authors/1/posts"), ("author_id", "1"), ("title", "Saved")])
            .await;
        sent.assert_redirect_to(format!("{page}?{POSTS}"));
        let html = get(&app, &admin, &format!("{page}?{POSTS}"), false).await;
        assert!(!html.contains("nv-delete-record"));
    }
    // On its own, the record opens as it is.
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("author_id", "1"), ("title", "Saved")])
        .await
        .assert_redirect_to("/admin/posts/1");
    Ok(())
}

#[tokio::test]
async fn what_the_list_takes_away_the_server_refuses() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    // Sent from a page opened from the list without delete, or from the list itself.
    for (name, value) in [("_via", "authors/1/posts"), ("back", "/admin/related/authors/1/posts")] {
        for action in ["delete", "shred"] {
            app.post(format!("/admin/posts/actions/{action}"))
                .acting_as(&admin)
                .form([("records[]", "1"), (name, value), ("_confirmed", "1")])
                .await
                .assert_forbidden();
        }
    }
    // Saved from a form opened from the read-only list.
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("_via", "authors/1/shown"), ("author_id", "1"), ("title", "Changed")])
        .await
        .assert_forbidden();
    // From the list without delete the form still saves.
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("_via", "authors/1/posts"), ("author_id", "1"), ("title", "Changed")])
        .await
        .assert_redirect();
    // On its own, the record is deleted as its policy says.
    app.post("/admin/posts/actions/delete")
        .acting_as(&admin)
        .form([("records[]", "1"), ("_confirmed", "1")])
        .await
        .assert_redirect();
    Ok(())
}

#[tokio::test]
async fn the_records_own_pages_keep_the_lists_limits() -> laravel::Result<()> {
    let (app, admin, _) = app(sqlite()).await?;
    blog(&app).await?;
    // The tabs lead on in the same list.
    let html = get(&app, &admin, &format!("/admin/posts/1?{POSTS}"), false).await;
    assert!(
        html.contains(&format!("href=\"/admin/posts/1/remarks?{POSTS}\"")),
        "{html}"
    );

    // Without a list the page offers everything, and its tabs name none.
    let html = get(&app, &admin, "/admin/posts/1/remarks", false).await;
    assert!(html.contains("id=\"nv-delete-record\""));
    assert!(html.contains("/admin/posts/actions/shred"));
    assert!(html.contains("href=\"/admin/posts/1/edit\""));
    assert!(!html.contains("via="));

    // From the list without delete: Edit, still in that list, but nothing that deletes.
    let html = get(&app, &admin, &format!("/admin/posts/1/remarks?{POSTS}"), false).await;
    assert!(!html.contains("nv-delete-record"));
    assert!(!html.contains("/admin/posts/actions/shred"));
    assert!(html.contains(&format!("href=\"/admin/posts/1/edit?{POSTS}\"")));
    assert!(html.contains(&format!("href=\"/admin/posts/1?{POSTS}\"")));
    assert!(html.contains(&format!("action=\"/admin/posts/1/remarks?{POSTS}\"")));

    // From the read-only list: no Edit either.
    let html = get(&app, &admin, &format!("/admin/posts/1/remarks?{SHOWN}"), false).await;
    assert!(!html.contains("/admin/posts/1/edit"));
    assert!(!html.contains("nv-delete-record"));

    // Sent, the page's form comes back to the page as it was opened.
    app.post(format!("/admin/posts/1/remarks?{POSTS}"))
        .acting_as(&admin)
        .form([("_form", "remark"), ("text", "Good")])
        .await
        .assert_redirect_to(format!("/admin/posts/1/remarks?{POSTS}"));
    Ok(())
}

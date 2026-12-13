//! A record's has-many relations are lists under its form: each the related resource's own
//! table of the record's related records, with its search, sorting, filters, pages and actions,
//! and an address of its own. A record created from a list is tied to the list's record,
//! whatever the form sent, and kept only when the list then holds it.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsTo, HasMany, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{RelatedLayout, Relations, Resource, Table};
use support::{QueryLog, User, app, app_with, assert_queries, on_each_database};

#[model]
pub struct Author {
    pub id: i64,
    pub name: String,
    pub hidden: bool,
    #[has_many]
    pub posts: HasMany<Post>,
    /// The same posts, without the drafts.
    #[has_many(foreign_key = "author_id", filter = Post::draft.eq(false))]
    pub published: HasMany<Post>,
}

#[model]
pub struct Post {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    pub draft: bool,
    #[default]
    pub secret: bool,
    #[belongs_to]
    pub author: BelongsTo<Author>,
}

/// Clerks may see the authors, but not change them.
pub struct AuthorPolicy;

#[laravel::auth::policy]
impl AuthorPolicy {
    pub fn view_any(_user: &User) -> bool {
        true
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn view(user: &User, _author: &Author) -> bool {
        !user.is_clerk
    }
    pub fn update(user: &User, _author: &Author) -> bool {
        !user.is_clerk
    }
    pub fn delete(_user: &User, _author: &Author) -> bool {
        true
    }
}

#[laravel::input(fills = Author)]
#[validate(anyone)]
pub struct StoreAuthor {
    #[validate(required)]
    pub name: String,
}

/// Authors, each with its posts and its published posts under the form.
pub struct Authors;

#[navis::resource(input = StoreAuthor, policy = AuthorPolicy, relations(posts, published))]
impl Resource for Authors {
    type Model = Author;

    /// A hidden author is nobody's to see.
    fn query(query: Builder<Author>, _user: &User) -> Builder<Author> {
        query.filter(Author::hidden.eq(false))
    }

    fn relations(relations: Relations<Author>) -> Relations<Author> {
        relations.list(Author::posts).list(Author::published).without_delete()
    }
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    pub author_id: i64,
    #[validate(required)]
    pub title: String,
    pub draft: bool,
}

pub struct Posts;

#[navis::resource(input = StorePost, relations(author))]
impl Resource for Posts {
    type Model = Post;

    /// A secret post is nobody's to see.
    fn query(query: Builder<Post>, _user: &User) -> Builder<Post> {
        query.filter(Post::secret.eq(false))
    }

    fn table(table: Table<Post>) -> Table<Post> {
        table
            .column(Post::title)
            .searchable()
            .sortable()
            .column(Post::author)
            .column(Post::draft)
            .filter(Post::draft)
            .filter(Post::author)
            .default_sort(Post::title, navis::Direction::Ascending)
    }
}

/// The tables; Ann (1) with "Ann one", "Ann two", the draft "Ann draft" and the secret "Ann
/// secret"; Bo (2) with "Bo one"; Eve (3) hidden, with "Eve one".
async fn blog(app: &Application) -> laravel::Result<User> {
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("authors", |table| {
                    table.id();
                    table.string("name");
                    table.boolean("hidden");
                })
                .await?;
            tx.schema()
                .create("posts", |table| {
                    table.id();
                    table.big_integer("author_id");
                    table.string("title");
                    table.boolean("draft").default(false);
                    table.boolean("secret").default(false);
                })
                .await
        })
        .await?;
        for (name, hidden) in [("Ann", false), ("Bo", false), ("Eve", true)] {
            create!(Author { name, hidden }).await?;
        }
        let posts = [
            (1, "Ann one", false, false),
            (1, "Ann two", false, false),
            (1, "Ann draft", true, false),
            (1, "Ann secret", false, true),
            (2, "Bo one", false, false),
            (3, "Eve one", false, false),
        ];
        for (author_id, title, draft, secret) in posts {
            create!(Post {
                author_id,
                title,
                draft,
                secret
            })
            .await?;
        }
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

/// Ann's posts after "Ann secret", numbered from `from` to `to`.
async fn more_posts(app: &Application, from: i64, to: i64) -> laravel::Result<()> {
    app.scope(async || {
        for number in from..=to {
            create!(Post {
                author_id: 1,
                title: format!("Ann {number:02}"),
                draft: false,
                secret: false
            })
            .await?;
        }
        Ok(())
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

/// The titles of the rows in a list that `of` names, in the list's order.
fn titles(list: &str, of: &[&str]) -> Vec<String> {
    let rows = list.find("<tbody").map_or(list, |at| &list[at..]);
    let mut found: Vec<(usize, String)> = of
        .iter()
        .filter_map(|title| Some((rows.find(&format!(">{title}<"))?, (*title).to_owned())))
        .collect();
    found.sort();
    found.into_iter().map(|(_, title)| title).collect()
}

const POSTS: [&str; 6] = ["Ann one", "Ann two", "Ann draft", "Ann secret", "Bo one", "Eve one"];

async fn the_edit_page_lists_the_records_related_to_it(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app_with(connection, |panel| panel.related_layout(RelatedLayout::Stacked)).await?;
    blog(&app).await?;
    let page = app.get("/admin/authors/1/edit").acting_as(&admin).await;
    page.assert_ok();
    // The author's own posts that the posts' resource shows, without the column that ties
    // them to the author, nor its filter.
    let posts = list(&page, "posts");
    assert_eq!(titles(&posts, &POSTS), ["Ann draft", "Ann one", "Ann two"]);
    page.assert_see("id=\"nv-related-posts-heading\">Posts</h2>");
    assert!(
        !posts.contains("data-col=\"author\""),
        "the author is the page's own: {posts}"
    );
    assert!(!posts.contains("id=\"nv-filter-author"), "{posts}");
    assert!(posts.contains("data-col=\"draft\""));
    // Its links lead to its own address, and the record's form stays put.
    assert!(
        posts.contains("href=\"/admin/related/authors/1/posts?sort=title\""),
        "{posts}"
    );
    assert!(posts.contains("hx-push-url=\"false\""));
    // Its rows lead to their own forms, naming the list, and actions, which come back here.
    assert!(posts.contains("href=\"/admin/posts/1/edit?via=authors%2F1%2Fposts\""));
    assert!(posts.contains("formaction=\"/admin/posts/actions/delete\""));
    assert!(posts.contains("name=\"back\" value=\"/admin/authors/1/edit\""));
    // A new post is the author's. Its button is the list's own, in its toolbar before the
    // search, outlined in grey like the toolbar's other buttons.
    page.assert_see("href=\"/admin/posts/create?via=authors%2F1%2Fposts&amp;back=%2Fadmin%2Fauthors%2F1%2Fedit\"");
    assert!(
        posts.contains("<div class=\"nv-related-actions\">")
            && posts.find("posts/create?via=").unwrap_or(usize::MAX) < posts.find("role=\"search\"").unwrap_or(0),
        "{posts}"
    );
    assert!(
        posts.contains("data-variant=\"outlined\" data-color=\"gray\""),
        "{posts}"
    );
    // The published ones, which the list can't delete.
    let published = list(&page, "published");
    assert_eq!(titles(&published, &POSTS), ["Ann one", "Ann two"]);
    assert!(!published.contains("/admin/posts/actions/delete"), "{published}");
    // A list of another author's records is that author's.
    let page = app.get("/admin/authors/2/edit").acting_as(&admin).await;
    assert_eq!(titles(&list(&page, "posts"), &POSTS), ["Bo one"]);
    // The form for a new author has no records to list.
    app.get("/admin/authors/create")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("nv-related-posts");
    Ok(())
}

async fn a_list_has_an_address_of_its_own(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = blog(&app).await?;
    // Searched, sorted and filtered by the posts' own table, among the author's posts.
    let page = app
        .get("/admin/related/authors/1/posts?search=ann&sort=-title&draft=0")
        .acting_as(&admin)
        .await;
    // The record's lists are tabs: the way back opens this one's, on the record's own page.
    page.assert_ok()
        .assert_see("<h1 class=\"nv-page-title\">Posts</h1>")
        .assert_see("href=\"/admin/authors/1?related=posts\"");
    let posts = list(&page, "posts");
    assert_eq!(titles(&posts, &POSTS), ["Ann two", "Ann one"]);
    // Its actions come back to it, as the address shows it.
    assert!(
        posts.contains("name=\"back\" value=\"/admin/related/authors/1/posts?search=ann&amp;draft=0&amp;sort=-title\""),
        "{posts}"
    );
    // Fetched by the list under the form, it keeps the form's address.
    let page = app
        .get("/admin/related/authors/1/posts?page=1")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Current-URL", "http://localhost/admin/authors/1/edit")
        .await;
    page.assert_ok();
    let posts = list(&page, "posts");
    assert!(posts.contains("hx-push-url=\"false\""));
    assert!(posts.contains("name=\"back\" value=\"/admin/authors/1/edit?related=posts\""));
    // Fetched by a tab of the form whose address names it, too.
    app.get("/admin/related/authors/1/posts")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Current-URL", "http://localhost/admin/authors/1/edit?related=posts")
        .await
        .assert_see("hx-push-url=\"false\"");
    // Only a record the user may change, of a list it has.
    for (address, status) in [
        ("/admin/related/authors/3/posts", 404),
        ("/admin/related/authors/9/posts", 404),
        ("/admin/related/authors/1/nothing", 404),
        ("/admin/related/nowhere/1/posts", 404),
    ] {
        app.get(address).acting_as(&admin).await.assert_status(status);
    }
    app.get("/admin/related/authors/1/posts")
        .acting_as(&clerk)
        .await
        .assert_status(403);
    Ok(())
}

async fn a_record_created_from_a_list_is_its_records(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = blog(&app).await?;
    // The form says whose the post is, and sends it as it is.
    let form = app
        .get("/admin/posts/create?via=authors/1/posts")
        .acting_as(&admin)
        .await;
    form.assert_ok()
        .assert_see("<input type=\"hidden\" name=\"author_id\" value=\"1\">")
        .assert_see("<p class=\"nv-picker-text\" id=\"nv-field-author_id\">Ann</p>")
        .assert_see("name=\"_via\" value=\"authors/1/posts\"")
        .assert_see("name=\"back\" value=\"/admin/authors/1/edit\"")
        .assert_dont_see("name=\"_another\"");
    // Whatever author the form names, the post is Ann's, and the form goes back to hers.
    app.post("/admin/posts")
        .acting_as(&admin)
        .form([
            ("_via", "authors/1/posts"),
            ("back", "/admin/authors/1/edit"),
            ("author_id", "2"),
            ("title", "Ann new"),
            ("draft", "0"),
        ])
        .await
        .assert_redirect_to("/admin/authors/1/edit");
    let made = app
        .scope(async || Post::query().filter(Post::title.eq("Ann new")).first().await)
        .await?
        .expect("the new post");
    assert_eq!(made.author_id, 1);
    // A list of a record the user may not change, or that isn't theirs to see, or that isn't
    // there, adds nothing.
    let post = |via: &'static str| {
        app.post("/admin/posts")
            .form([("_via", via), ("author_id", "1"), ("title", "Nope"), ("draft", "0")])
    };
    post("authors/1/posts").acting_as(&clerk).await.assert_status(403);
    post("authors/3/posts").acting_as(&admin).await.assert_status(404);
    post("authors/1/nothing").acting_as(&admin).await.assert_status(404);
    post("posts/1/author").acting_as(&admin).await.assert_status(404);
    app.get("/admin/posts/create?via=authors/1/posts")
        .acting_as(&clerk)
        .await
        .assert_status(403);
    let count = app
        .scope(async || Post::query().filter(Post::title.eq("Nope")).count().await)
        .await?;
    assert_eq!(count, 0);
    Ok(())
}

async fn a_list_keeps_only_records_it_then_holds(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    // A draft created from the published posts isn't one of them: nothing is kept, and the
    // dialog says why at the author.
    let answer = app
        .post("/admin/posts")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-dialog-form")
        .form([
            ("_via", "authors/1/published"),
            ("author_id", "1"),
            ("title", "Ann hidden draft"),
            ("draft", "1"),
        ])
        .await;
    answer
        .assert_status(422)
        .assert_see("This list can&#039;t add records that way.")
        .assert_see("name=\"_via\" value=\"authors/1/published\"")
        .assert_see("<p class=\"nv-picker-text\" id=\"nv-field-author_id\">Ann</p>");
    let count = app
        .scope(async || Post::query().filter(Post::title.eq("Ann hidden draft")).count().await)
        .await?;
    assert_eq!(count, 0, "the record was rolled back");
    // A published one is.
    app.post("/admin/posts")
        .acting_as(&admin)
        .form([
            ("_via", "authors/1/published"),
            ("back", "/admin/authors/1/edit"),
            ("author_id", "1"),
            ("title", "Ann out"),
            ("draft", "0"),
        ])
        .await
        .assert_redirect_to("/admin/authors/1/edit");
    Ok(())
}

async fn the_lists_actions_and_forms_come_back_to_the_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    app.post("/admin/posts/actions/delete")
        .acting_as(&admin)
        .form([
            ("records[]", "1"),
            ("back", "/admin/authors/1/edit"),
            ("_confirmed", "1"),
        ])
        .await
        .assert_redirect_to("/admin/authors/1/edit");
    app.post("/admin/posts/2")
        .acting_as(&admin)
        .form([
            ("back", "/admin/related/authors/1/posts?sort=-title"),
            ("author_id", "1"),
            ("title", "Ann two again"),
            ("draft", "0"),
        ])
        .await
        .assert_redirect_to("/admin/related/authors/1/posts?sort=-title");
    // Not to a page that lists other records.
    app.post("/admin/posts/2")
        .acting_as(&admin)
        .form([
            ("back", "/admin/related/authors/1/elsewhere"),
            ("author_id", "1"),
            ("title", "Ann two"),
            ("draft", "0"),
        ])
        .await
        .assert_redirect_to("/admin/posts");
    Ok(())
}

/// Every `id="…"` of a page that appears more than once.
fn repeated_ids(page: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut repeated = Vec::new();
    for part in page.split(" id=\"").skip(1) {
        let id = part.split('"').next().unwrap_or_default().to_owned();
        if !seen.insert(id.clone()) {
            repeated.push(id);
        }
    }
    repeated
}

async fn two_lists_on_one_page_share_no_ids(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app_with(connection, |panel| panel.related_layout(RelatedLayout::Stacked)).await?;
    blog(&app).await?;
    // Both lists are tables of posts, with the same filters and columns.
    let page = app.get("/admin/authors/1/edit").acting_as(&admin).await;
    page.assert_ok();
    assert_eq!(repeated_ids(&page.text()), Vec::<String>::new());
    let posts = list(&page, "posts");
    assert!(posts.contains("id=\"nv-related-posts-filter-menu\""), "{posts}");
    assert!(posts.contains("id=\"nv-related-posts-filter-form-draft\""), "{posts}");
    let published = list(&page, "published");
    assert!(
        published.contains("id=\"nv-related-published-filter-menu\""),
        "{published}"
    );
    // A set filter's chip, from the list's own address.
    let page = app
        .get("/admin/related/authors/1/posts?draft=0")
        .acting_as(&admin)
        .await;
    page.assert_ok()
        .assert_see("id=\"nv-related-posts-filter-draft\" data-filter-chip=\"draft\"");
    assert_eq!(repeated_ids(&page.text()), Vec::<String>::new());
    // The resource's own table keeps its ids.
    app.get("/admin/posts?draft=0")
        .acting_as(&admin)
        .await
        .assert_see("id=\"nv-filter-menu\"")
        .assert_see("id=\"nv-filter-draft\" data-filter-chip=\"draft\"");
    Ok(())
}

async fn a_lists_filter_pick_page_leads_back_to_the_list(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    // Without the script a filter's records are picked on a page of their own, whose records
    // lead back to the list they filter.
    app.get("/admin/pick/posts/filters/author?back=%2Fadmin%2Frelated%2Fauthors%2F1%2Fposts%3Fdraft%3D0")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/related/authors/1/posts?draft=0&amp;author=2\"");
    // Not to a list the posts aren't in.
    app.get("/admin/pick/posts/filters/author?back=%2Fadmin%2Frelated%2Fauthors%2F1%2Felsewhere")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("/admin/related/authors/1/elsewhere");
    Ok(())
}

async fn a_generated_form_names_a_belongs_to_by_its_relation(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    // The posts' form is generated: its `author_id` picks an author, and says so.
    let page = app.get("/admin/posts/1/edit").acting_as(&admin).await;
    page.assert_ok().assert_dont_see("Author id");
    assert!(
        page.text().contains("for=\"nv-field-author_id\">Author"),
        "{}",
        page.text()
    );
    Ok(())
}

/// The record's form and a list's own page read each list with two queries, a count and a
/// page, as many with fifty related records as with three.
async fn a_list_reads_its_records_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let log = QueryLog::listen(&app).await;
    blog(&app).await?;
    // What the first rows say about the columns, once per application.
    app.get("/admin/posts").acting_as(&admin).await.assert_ok();
    let pages = async || {
        let (page, edit) = log.count(app.get("/admin/authors/1/edit").acting_as(&admin)).await;
        page.assert_ok();
        let rows = list(&page, "posts").matches("<tr data-key=").count();
        let (page, own) = log
            .count(app.get("/admin/related/authors/1/posts?sort=-title").acting_as(&admin))
            .await;
        page.assert_ok();
        (edit, own, rows)
    };
    let (few_edit, few_own, few_rows) = pages().await;
    more_posts(&app, 10, 56).await?;
    let (many_edit, many_own, many_rows) = pages().await;
    assert_eq!((few_rows, many_rows), (3, 25), "the list shows a page of the rows");
    // The author, then each list's count and page.
    assert_queries("the edit page with two lists", &few_edit, &many_edit, 5);
    // The author, then the list's count and page.
    assert_queries("a list's own page", &few_own, &many_own, 3);
    Ok(())
}

/// Several lists under a form are tabs, each with its icon and how many records it holds: the
/// open one's list is drawn, the others are fetched when opened; each tab is a link to the page
/// with it open, so they work without the script.
async fn several_lists_are_tabs(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let page = app.get("/admin/authors/1/edit").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("<div class=\"nv-tabs nv-related-tabs\" role=\"tablist\" aria-label=\"Related records\" data-tabs>")
        .assert_see_in_order(&[
            "href=\"/admin/authors/1/edit?related=posts\"",
            "aria-selected=\"true\" aria-current=\"page\"",
            "data-related-tab=\"/admin/related/authors/1/posts\"",
            "<svg",
            "<span>Posts</span><span class=\"nv-badge\" data-color=\"gray\" data-size=\"xs\" id=\"nv-related-posts-count\" data-related-count>3</span>",
            "href=\"/admin/authors/1/edit?related=published\"",
            "aria-selected=\"false\" tabindex=\"-1\"",
            "<span>Published</span><span class=\"nv-badge\" data-color=\"gray\" data-size=\"xs\" id=\"nv-related-published-count\" data-related-count>2</span>",
        ])
        // The open tab's list, with its buttons; the other tab's panel waits empty.
        .assert_see("id=\"nv-related-posts\"")
        .assert_see("name=\"back\" value=\"/admin/authors/1/edit?related=posts\"")
        .assert_dont_see("id=\"nv-related-published\"")
        .assert_see("id=\"nv-related-published-panel\" aria-labelledby=\"nv-related-published-tab\" hidden></div>");
    // The address opens another tab, as the tab's link does without the script.
    let page = app
        .get("/admin/authors/1/edit?related=published")
        .acting_as(&admin)
        .await;
    page.assert_ok()
        .assert_see("id=\"nv-related-published\"")
        .assert_dont_see("id=\"nv-related-posts\"")
        .assert_see("id=\"nv-related-posts-panel\" aria-labelledby=\"nv-related-posts-tab\" hidden></div>");
    // A list it doesn't have opens the first.
    app.get("/admin/authors/1/edit?related=nothing")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("id=\"nv-related-posts\"");
    // A record deleted in a tab brings back the record's page, of which the script swaps in the
    // list and takes the tabs' counts, now one fewer.
    let location = "{\"path\":\"/admin/authors/1/edit?related=posts\",\"target\":\"#nv-related-posts\",\"select\":\"#nv-related-posts\",\"swap\":\"morph:outerHTML\"}";
    app.post("/admin/posts/actions/delete")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("Navis-List", "nv-related-posts")
        .form([
            ("records[]", "1"),
            ("back", "/admin/authors/1/edit?related=posts"),
            ("_confirmed", "1"),
        ])
        .await
        .assert_header("hx-location", location);
    app.get("/admin/authors/1/edit?related=posts")
        .acting_as(&admin)
        .await
        .assert_see("id=\"nv-related-posts-count\" data-related-count>2</span>");
    Ok(())
}

on_each_database! {
    the_edit_page_lists_the_records_related_to_it => "navis_related_lists_1",
    a_list_has_an_address_of_its_own => "navis_related_lists_2",
    a_record_created_from_a_list_is_its_records => "navis_related_lists_3",
    a_list_keeps_only_records_it_then_holds => "navis_related_lists_4",
    the_lists_actions_and_forms_come_back_to_the_record => "navis_related_lists_5",
    a_list_reads_its_records_once => "navis_related_lists_6",
    two_lists_on_one_page_share_no_ids => "navis_related_lists_7",
    a_lists_filter_pick_page_leads_back_to_the_list => "navis_related_lists_8",
    a_generated_form_names_a_belongs_to_by_its_relation => "navis_related_lists_9",
    several_lists_are_tabs => "navis_related_lists_10",
}

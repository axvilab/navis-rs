//! A table filters by its relations: by the records of a belongs-to or many-to-many, picked by
//! their titles, by whether a has-many or many-to-many has any related records, and by how many
//! it has at least. Each goes through the related resource, among the records the user sees
//! there, and only for those who see it.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsTo, BelongsToMany, HasMany, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{Resource, Table};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Author {
    pub id: i64,
    pub name: String,
    pub hidden: bool,
    #[has_many]
    pub posts: HasMany<Post>,
    /// The same posts, filtered by how many there are.
    #[has_many(foreign_key = "author_id")]
    pub stories: HasMany<Post>,
}

#[model]
pub struct Post {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    pub draft: bool,
    #[belongs_to]
    pub author: BelongsTo<Author>,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag>,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
    pub secret: bool,
    #[belongs_to_many]
    pub posts: BelongsToMany<Post>,
}

/// Clerks don't see the authors.
pub struct AuthorPolicy;

#[laravel::auth::policy]
impl AuthorPolicy {
    pub fn view_any(user: &User) -> bool {
        !user.is_clerk
    }
    pub fn create(_user: &User) -> bool {
        true
    }
    pub fn view(_user: &User, _author: &Author) -> bool {
        true
    }
    pub fn update(_user: &User, _author: &Author) -> bool {
        true
    }
    pub fn delete(_user: &User, _author: &Author) -> bool {
        true
    }
}

/// Authors by whether they have posts, and by how many.
pub struct Authors;

#[navis::resource(policy = AuthorPolicy, relations(posts, stories))]
impl Resource for Authors {
    type Model = Author;

    /// A hidden author is nobody's to see.
    fn query(query: Builder<Author>, _user: &User) -> Builder<Author> {
        query.filter(Author::hidden.eq(false))
    }

    fn table(table: Table<Author>) -> Table<Author> {
        table
            .column(Author::name)
            .searchable()
            .filter(Author::posts)
            .filter(Author::stories)
            .at_least()
    }
}

/// Posts by their author and by their tags.
pub struct Posts;

#[navis::resource(relations(author, tags))]
impl Resource for Posts {
    type Model = Post;

    /// A draft is nobody's to see.
    fn query(query: Builder<Post>, _user: &User) -> Builder<Post> {
        query.filter(Post::draft.eq(false))
    }

    fn table(table: Table<Post>) -> Table<Post> {
        table
            .column(Post::title)
            .filter(Post::author)
            .filter(Post::tags)
            .export_csv()
    }
}

/// Tags by whether they have posts.
pub struct Tags;

#[navis::resource(relations(posts))]
impl Resource for Tags {
    type Model = Tag;

    /// A secret tag is nobody's to see.
    fn query(query: Builder<Tag>, _user: &User) -> Builder<Tag> {
        query.filter(Tag::secret.eq(false))
    }

    fn table(table: Table<Tag>) -> Table<Tag> {
        table.column(Tag::name).searchable().filter(Tag::posts).presence()
    }
}

/// The tables; Ann (1) with two posts, Bo (2) with one, Cy (3) with none, Dee (4) with only a
/// draft, Eve (5) hidden with one; Rust (1) on Ann's posts, the secret Plans (2) on Bo's, and
/// Laravel (3) only on Dee's draft.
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
                    table.boolean("draft");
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
                })
                .await
        })
        .await?;
        for (name, hidden) in [
            ("Ann", false),
            ("Bo", false),
            ("Cy", false),
            ("Dee", false),
            ("Eve", true),
        ] {
            create!(Author { name, hidden }).await?;
        }
        let rust = create!(Tag {
            name: "Rust",
            secret: false
        })
        .await?;
        let plans = create!(Tag {
            name: "Plans",
            secret: true
        })
        .await?;
        let laravel = create!(Tag {
            name: "Laravel",
            secret: false
        })
        .await?;
        let posts = [
            (1, "Ann one", false),
            (1, "Ann two", false),
            (2, "Bo one", false),
            (4, "Dee draft", true),
            (5, "Eve one", false),
        ];
        for (author_id, title, draft) in posts {
            let post = create!(Post {
                author_id,
                title,
                draft
            })
            .await?;
            let tag = match title {
                "Ann one" | "Ann two" => rust.id,
                "Bo one" => plans.id,
                _ => laravel.id,
            };
            if title != "Eve one" {
                post.tags().attach([tag]).await?;
            }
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

const POSTS: [&str; 4] = ["Ann one", "Ann two", "Bo one", "Eve one"];
const AUTHORS: [&str; 4] = ["Ann", "Bo", "Cy", "Dee"];
const TAGS: [&str; 3] = ["Rust", "Plans", "Laravel"];

/// The names of the rows in a page, as `of` lists them.
fn names(page: &TestResponse, of: &[&str]) -> Vec<String> {
    let text = page.text();
    let rows = text.find("<tbody").map_or(text.as_str(), |at| &text[at..]);
    of.iter()
        .filter(|name| rows.contains(&format!(">{name}<")))
        .map(|name| (*name).to_owned())
        .collect()
}

/// What the chip of the filter `name` says it is set to.
fn chip(page: &TestResponse, name: &str) -> String {
    let text = page.text();
    let start = text
        .find(&format!("id=\"nv-filter-{name}\""))
        .unwrap_or_else(|| panic!("no chip for {name} in {text}"));
    let value = &text[start..];
    let value = &value[value.find("nv-filter-value").unwrap_or(0)..];
    let value = &value[value.find('>').map_or(0, |at| at + 1)..];
    value[..value.find('<').unwrap_or(0)].to_owned()
}

/// A chip names as many of its values as the panel says, counts the rest, and names them all
/// in its tooltip.
async fn a_chip_names_its_first_values_and_counts_the_rest(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = support::app_with(connection, |panel| panel.chip_values(1)).await?;
    blog(&app).await?;
    let page = app.get("/admin/posts?tags=1").acting_as(&admin).await;
    assert_eq!(chip(&page, "tags"), "Rust");
    let page = app.get("/admin/posts?tags=3&tags=1").acting_as(&admin).await;
    assert_eq!(chip(&page, "tags"), "Laravel");
    // How many more stands apart, so a long title never hides it.
    page.assert_see("<span class=\"nv-filter-more\">+1</span>");
    page.assert_see("data-tooltip=\"Laravel, Rust\"");
    Ok(())
}

/// A chip told to name none of its values only counts them, and names them in its tooltip.
async fn a_chip_may_only_count_its_values(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = support::app_with(connection, |panel| panel.chip_values(0)).await?;
    blog(&app).await?;
    let page = app.get("/admin/posts?tags=3&tags=1").acting_as(&admin).await;
    assert_eq!(chip(&page, "tags"), "");
    page.assert_see("<span class=\"nv-filter-more\" data-tooltip=\"Laravel, Rust\">+2</span>");
    Ok(())
}

async fn a_belongs_to_filter_keeps_the_rows_of_the_records_picked(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = blog(&app).await?;
    // Few authors: each one to tick, by name; the hidden one isn't offered.
    let page = app.get("/admin/posts").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("name=\"author\" id=\"nv-filter-author-1\" value=\"1\"")
        .assert_see("Ann")
        .assert_dont_see("id=\"nv-filter-author-5\"");
    let page = app.get("/admin/posts?author=1").acting_as(&admin).await;
    page.assert_ok();
    assert_eq!(names(&page, &POSTS), ["Ann one", "Ann two"]);
    // The chip names the author, not the key.
    assert_eq!(chip(&page, "author"), "Ann");
    let page = app.get("/admin/posts?author=2&author=1").acting_as(&admin).await;
    assert_eq!(names(&page, &POSTS), ["Ann one", "Ann two", "Bo one"]);
    assert_eq!(chip(&page, "author"), "Bo, Ann");
    // An author the user doesn't see keeps no row, and the chip doesn't name them.
    let page = app.get("/admin/posts?author=5").acting_as(&admin).await;
    assert!(names(&page, &POSTS).is_empty());
    assert_eq!(chip(&page, "author"), "");
    assert!(!page.text().contains(">Eve<"));
    // The download keeps the filter.
    let file = app.get("/admin/posts/export?author=2").acting_as(&admin).await;
    let text = file.text();
    assert!(text.contains("Bo one") && !text.contains("Ann one"), "{text}");
    // Who doesn't see the authors gets no such filter, and the address can't set it.
    let page = app.get("/admin/posts?author=1").acting_as(&clerk).await;
    page.assert_ok().assert_dont_see("name=\"author\"");
    assert_eq!(names(&page, &POSTS), ["Ann one", "Ann two", "Bo one", "Eve one"]);
    Ok(())
}

async fn a_has_filter_keeps_rows_with_or_without_related_records(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let page = app.get("/admin/authors?posts=yes").acting_as(&admin).await;
    page.assert_ok();
    assert_eq!(names(&page, &AUTHORS), ["Ann", "Bo"]);
    assert_eq!(chip(&page, "posts"), "Some");
    // Dee's draft is nobody's to see, so she has none.
    let page = app.get("/admin/authors?posts=no").acting_as(&admin).await;
    assert_eq!(names(&page, &AUTHORS), ["Cy", "Dee"]);
    assert_eq!(chip(&page, "posts"), "None");
    // A many-to-many asked the same way; Laravel's only post is a draft.
    let page = app.get("/admin/tags?posts=yes").acting_as(&admin).await;
    page.assert_ok().assert_see("name=\"posts\" id=\"nv-filter-posts-yes\"");
    assert_eq!(names(&page, &TAGS), ["Rust"]);
    let page = app.get("/admin/tags?posts=no").acting_as(&admin).await;
    assert_eq!(names(&page, &TAGS), ["Laravel"]);
    Ok(())
}

async fn a_many_to_many_filter_keeps_the_rows_linked_to_any_record_picked(
    connection: ConnectionConfig,
) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    // Each tag the user sees to tick, by name.
    let page = app.get("/admin/posts").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("name=\"tags\" id=\"nv-filter-tags-1\" value=\"1\"")
        .assert_see("name=\"tags\" id=\"nv-filter-tags-3\" value=\"3\"")
        .assert_dont_see("id=\"nv-filter-tags-2\"");
    let page = app.get("/admin/posts?tags=1").acting_as(&admin).await;
    assert_eq!(names(&page, &POSTS), ["Ann one", "Ann two"]);
    assert_eq!(chip(&page, "tags"), "Rust");
    // Any of them; Laravel's only post is a draft.
    let page = app.get("/admin/posts?tags=3&tags=1").acting_as(&admin).await;
    assert_eq!(names(&page, &POSTS), ["Ann one", "Ann two"]);
    assert_eq!(chip(&page, "tags"), "Laravel, Rust");
    let page = app.get("/admin/posts?tags=3").acting_as(&admin).await;
    assert!(names(&page, &POSTS).is_empty());
    // A secret tag keeps no row, and the chip doesn't name it.
    let page = app.get("/admin/posts?tags=2").acting_as(&admin).await;
    assert!(names(&page, &POSTS).is_empty());
    assert_eq!(chip(&page, "tags"), "");
    // The pick address offers the tags the user sees.
    app.get("/admin/pick/posts/filters/tags?search=a")
        .header("HX-Request", "true")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("<option value=\"3\">Laravel</option>")
        .assert_dont_see("Plans");
    // The download keeps the filter.
    let text = app.get("/admin/posts/export?tags=1").acting_as(&admin).await.text();
    assert!(text.contains("Ann two") && !text.contains("Bo one"), "{text}");
    Ok(())
}

async fn a_count_filter_keeps_rows_with_at_least_that_many(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let page = app.get("/admin/authors").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("type=\"number\" name=\"stories\" value=\"\" min=\"1\"");
    // Dee's draft and Eve's hidden post aren't counted; Eve isn't listed at all.
    let page = app.get("/admin/authors?stories=1").acting_as(&admin).await;
    assert_eq!(names(&page, &AUTHORS), ["Ann", "Bo"]);
    assert_eq!(chip(&page, "stories"), "At least 1");
    let page = app.get("/admin/authors?stories=2").acting_as(&admin).await;
    page.assert_see("type=\"number\" name=\"stories\" value=\"2\"");
    assert_eq!(names(&page, &AUTHORS), ["Ann"]);
    // Nothing a count understands sets nothing.
    let page = app.get("/admin/authors?stories=0").acting_as(&admin).await;
    assert_eq!(names(&page, &AUTHORS), AUTHORS);
    let page = app.get("/admin/authors?stories=many").acting_as(&admin).await;
    assert_eq!(names(&page, &AUTHORS), AUTHORS);
    Ok(())
}

async fn many_records_are_picked_through_the_pick_address(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = blog(&app).await?;
    app.scope(async || {
        for number in 1..=50 {
            create!(Author {
                name: format!("Writer {number:02}"),
                hidden: false
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    // Too many to list: the select holds the one picked and asks for the rest.
    let page = app.get("/admin/posts?author=2").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("data-pick-url=\"/admin/pick/posts/filters/author\"")
        // Its chips stop at the panel's two, as the filter's chip does; the list ticks them.
        .assert_see("data-chip-values=\"2\"")
        .assert_see("tom-select-checkbox-options-2.7.0.js")
        .assert_see("<option value=\"2\" selected>Bo</option>")
        .assert_dont_see("Writer 01");
    assert_eq!(chip(&page, "author"), "Bo");
    // With the script: a page of options found by the authors' search.
    let options = app
        .get("/admin/pick/posts/filters/author?search=writer")
        .header("HX-Request", "true")
        .acting_as(&admin)
        .await;
    options
        .assert_ok()
        .assert_see("<option value=\"55\">Writer 50</option>")
        .assert_header("Navis-Pick-Next", "2");
    let options = app
        .get("/admin/pick/posts/filters/author?search=eve")
        .header("HX-Request", "true")
        .acting_as(&admin)
        .await;
    options.assert_ok().assert_dont_see("Eve");
    // Without it: a page whose records lead back to the table, keeping what was picked.
    let page = app
        .get("/admin/pick/posts/filters/author?search=ann&back=%2Fadmin%2Fposts%3Fauthor%3D2")
        .acting_as(&admin)
        .await;
    page.assert_ok()
        .assert_see("href=\"/admin/posts?author=2&amp;author=1\"");
    // Never back to another page.
    let page = app
        .get("/admin/pick/posts/filters/author?search=ann&back=%2Fadmin%2Fauthors")
        .acting_as(&admin)
        .await;
    page.assert_ok()
        .assert_see("<span class=\"nv-pick-record\">Ann</span>")
        .assert_dont_see("author=1");
    // Only a filter by records, and only for who sees the authors.
    app.get("/admin/pick/authors/filters/posts")
        .acting_as(&admin)
        .await
        .assert_status(404);
    app.get("/admin/pick/posts/filters/author")
        .acting_as(&clerk)
        .await
        .assert_status(403);
    Ok(())
}

async fn a_filtered_page_reads_the_filters_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/posts").acting_as(&admin).await.assert_ok();
    let few = log
        .count(app.get("/admin/posts?author=1,2&tags=1").acting_as(&admin))
        .await
        .1;
    let few_authors = log
        .count(app.get("/admin/authors?posts=yes&stories=2").acting_as(&admin))
        .await
        .1;
    app.scope(async || {
        for number in 1..=47 {
            create!(Post {
                author_id: 1 + number % 2,
                title: format!("Post {number:02}"),
                draft: false
            })
            .await?;
        }
        for number in 1..=46 {
            create!(Author {
                name: format!("Writer {number:02}"),
                hidden: false
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let many = log
        .count(app.get("/admin/posts?author=1,2&tags=1&per_page=50").acting_as(&admin))
        .await
        .1;
    let many_authors = log
        .count(
            app.get("/admin/authors?posts=yes&stories=2&per_page=50")
                .acting_as(&admin),
        )
        .await
        .1;
    // The user, the count, the page, and the authors and the tags offered: how many, then all
    // of them.
    assert_queries("a table filtered by a belongs-to and a many-to-many", &few, &many, 7);
    // The user, the count and the page.
    assert_queries(
        "a table filtered by a has-many's presence and count",
        &few_authors,
        &many_authors,
        3,
    );
    Ok(())
}

/// Whether a query reads the authors or the tags a filter offers.
fn reads_offers(queries: &[String]) -> bool {
    queries.iter().any(|sql| {
        let sql = sql.to_lowercase();
        ["authors", "tags"]
            .iter()
            .any(|table| sql.contains(&format!("from \"{table}\"")) || sql.contains(&format!("from `{table}`")))
    })
}

/// A search the script swaps in reads the rows, not the records the filters offer; the whole
/// page has them.
async fn a_swapped_list_leaves_the_filters_records_out(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/posts").acting_as(&admin).await.assert_ok();
    let (_, page) = log.count(app.get("/admin/posts?search=Ann").acting_as(&admin)).await;
    assert!(reads_offers(&page), "{page:#?}");
    let (_, swap) = log
        .count(
            app.get("/admin/posts?search=Ann")
                .header("HX-Request", "true")
                .acting_as(&admin),
        )
        .await;
    assert!(!reads_offers(&swap), "{swap:#?}");
    // The count and the page: four fewer than the whole page, which asks how many authors and
    // tags there are and reads them.
    assert_eq!(swap.len(), 2, "{swap:#?}");
    assert_eq!(page.len(), swap.len() + 4, "{page:#?}");
    Ok(())
}

/// A swapped-in list's filter by records fetches its form when it opens, and its own form keeps
/// its records while it is being used; the address bar moves only for the latter.
async fn a_filters_records_arrive_when_its_form_opens(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let swap = app
        .get("/admin/posts?author=2")
        .header("HX-Request", "true")
        .acting_as(&admin)
        .await;
    swap.assert_ok()
        .assert_see("hx-get=\"/admin/posts?author=2\" hx-trigger=\"intersect once\" hx-target=\"this\"")
        .assert_see("Navis-Filter-Options")
        .assert_dont_see("id=\"nv-filter-author-1\"");
    // The chip still names the author picked.
    assert_eq!(chip(&swap, "author"), "Bo");
    let opened = app
        .get("/admin/posts?author=2")
        .header("HX-Request", "true")
        .header("Navis-Filter-Options", "author")
        .acting_as(&admin)
        .await;
    opened
        .assert_ok()
        .assert_see("id=\"nv-filter-author-1\" value=\"1\"")
        .assert_header_missing("HX-Push-Url");
    // The tags' form, not asked for, still waits.
    opened.assert_dont_see("id=\"nv-filter-tags-1\"");
    let used = app
        .get("/admin/posts?author=2&author=1")
        .header("HX-Request", "true")
        .header("Navis-Filter", "author")
        .acting_as(&admin)
        .await;
    used.assert_ok()
        .assert_see("id=\"nv-filter-menu-author-1\" value=\"1\"")
        .assert_header_present("HX-Push-Url");
    Ok(())
}

on_each_database! {
    a_swapped_list_leaves_the_filters_records_out => "navis_relation_filters_swap",
    a_filters_records_arrive_when_its_form_opens => "navis_relation_filters_open",
    a_chip_names_its_first_values_and_counts_the_rest => "navis_relation_filters_chips",
    a_chip_may_only_count_its_values => "navis_relation_filters_chips_counted",
    a_belongs_to_filter_keeps_the_rows_of_the_records_picked => "navis_relation_filters_1",
    a_has_filter_keeps_rows_with_or_without_related_records => "navis_relation_filters_2",
    many_records_are_picked_through_the_pick_address => "navis_relation_filters_3",
    a_filtered_page_reads_the_filters_once => "navis_relation_filters_4",
    a_many_to_many_filter_keeps_the_rows_linked_to_any_record_picked => "navis_relation_filters_5",
    a_count_filter_keeps_rows_with_at_least_that_many => "navis_relation_filters_6",
}

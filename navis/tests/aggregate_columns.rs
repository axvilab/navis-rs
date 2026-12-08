//! A has-many or many-to-many relation is a column of its table too: the related records'
//! titles, a few and how many more, or a count, whether any exist, a sum, the largest, the
//! smallest or the average of a column of theirs. Each counts only the related records the user
//! sees, a page reads each with one query whatever its size, and a table sorts by them.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsTo, BelongsToMany, HasMany, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use navis::{Resource, Table};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Author {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub posts: HasMany<Post>,
}

#[model]
pub struct Post {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    pub votes: i64,
    pub published_at: Timestamp,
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
}

/// Each author's posts: how many, their votes, the latest, whether any.
pub struct Authors;

#[navis::resource(relations(posts))]
impl Resource for Authors {
    type Model = Author;

    fn table(table: Table<Author>) -> Table<Author> {
        table
            .column(Author::name)
            .column(Author::posts)
            .count()
            .sortable()
            .column(Author::posts)
            .sum(Post::votes)
            .label("Votes")
            .sortable()
            .column(Author::posts)
            .max(Post::published_at)
            .label("Latest")
            .date()
            .sortable()
            .column(Author::posts)
            .exists()
            .label("Writes")
            .export_csv()
    }
}

/// A post's tags by name, two at most.
pub struct Posts;

#[navis::resource(relations(author, tags))]
impl Resource for Posts {
    type Model = Post;

    /// A draft is nobody's to see, so no column counts it.
    fn query(query: Builder<Post>, _user: &User) -> Builder<Post> {
        query.filter(Post::draft.eq(false))
    }

    fn table(table: Table<Post>) -> Table<Post> {
        table
            .column(Post::title)
            .searchable()
            .column(Post::tags)
            .at_most(2)
            .searchable()
            .column(Post::tags)
            .count()
            .sortable()
            .export_csv()
    }
}

/// Clerks don't see the tags.
pub struct TagPolicy;

#[laravel::auth::policy]
impl TagPolicy {
    pub fn view_any(user: &User) -> bool {
        !user.is_clerk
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

/// The tables; Ann with three posts (one a draft), Bo with one, Cy with none; tags.
async fn blog(app: &Application) -> laravel::Result<User> {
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
                    table.big_integer("votes");
                    table.timestamp("published_at");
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
        let ann = create!(Author { name: "Ann" }).await?;
        let bo = create!(Author { name: "Bo" }).await?;
        create!(Author { name: "Cy" }).await?;
        let mut tags = Vec::new();
        for (name, secret) in [
            ("Rust", false),
            ("Laravel", false),
            ("Go", false),
            ("Zig", false),
            ("Plans", true),
        ] {
            tags.push(create!(Tag { name, secret }).await?);
        }
        let posts = [
            (ann.id, "Ann one", 5, "2026-03-01T10:00:00Z", false),
            (ann.id, "Ann two", 7, "2026-05-01T10:00:00Z", false),
            (ann.id, "Ann draft", 100, "2026-09-01T10:00:00Z", true),
            (bo.id, "Bo one", 20, "2026-01-01T10:00:00Z", false),
        ];
        for (author_id, title, votes, published_at, draft) in posts {
            let post = create!(Post {
                author_id,
                title,
                votes,
                published_at: published_at.parse::<Timestamp>()?,
                draft
            })
            .await?;
            if title == "Ann one" {
                post.tags()
                    .attach(tags.iter().map(|tag| tag.id).collect::<Vec<_>>())
                    .await?;
            }
            if title == "Bo one" {
                post.tags().attach([tags[2].id]).await?;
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

/// The row of the record `key` in a page.
fn row(page: &TestResponse, key: i64) -> String {
    let text = page.text();
    let start = text
        .find(&format!("data-key=\"{key}\""))
        .unwrap_or_else(|| panic!("no row {key} in {text}"));
    let end = text[start..].find("</tr>").map_or(text.len(), |end| start + end);
    text[start..end].to_owned()
}

/// The names of the rows in a page, in order.
fn names(page: &TestResponse, of: &[&str]) -> Vec<String> {
    let text = page.text();
    let mut found: Vec<(usize, String)> = of
        .iter()
        .filter_map(|name| text.find(&format!(">{name}<")).map(|at| (at, (*name).to_owned())))
        .collect();
    found.sort();
    found.into_iter().map(|(_, name)| name).collect()
}

async fn aggregates_count_what_the_user_sees(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let page = app.get("/admin/authors").acting_as(&admin).await;
    page.assert_ok()
        .assert_see("data-col=\"posts_count\"")
        .assert_see("Posts count")
        .assert_see("Votes");
    // Ann's draft isn't counted, summed or the latest.
    let ann = row(&page, 1);
    assert!(ann.contains("data-col=\"posts_count\" data-align=\"end\""), "{ann}");
    assert!(ann.contains("<span class=\"nv-cell-text\">2</span>"), "{ann}");
    assert!(ann.contains("<span class=\"nv-cell-text\">12</span>"), "{ann}");
    assert!(ann.contains("May 1, 2026"), "{ann}");
    assert!(ann.contains("aria-label=\"Yes\""), "{ann}");
    // Cy has none: no posts, nothing to sum, no latest.
    let cy = row(&page, 3);
    assert!(cy.contains("<span class=\"nv-cell-text\">0</span>"), "{cy}");
    assert!(cy.contains("aria-label=\"No\""), "{cy}");
    assert!(cy.contains("is-placeholder"), "{cy}");
    Ok(())
}

async fn titles_show_a_few_and_how_many_more(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = blog(&app).await?;
    let page = app.get("/admin/posts").acting_as(&admin).await;
    page.assert_ok();
    // Four tags the user sees: two shown, all four named where the pointer rests; the secret
    // one is neither shown nor counted.
    let first = row(&page, 1);
    // A click on "+2" shows all four in the cell, without the script too.
    assert!(
        first.contains(">Rust, Laravel</span><details class=\"nv-cell-many\"><summary class=\"nv-cell-more\"><span class=\"nv-cell-more-closed\">+2"),
        "{first}"
    );
    assert!(
        first.contains("<span class=\"nv-cell-all\">Rust, Laravel, Go, Zig</span>"),
        "{first}"
    );
    assert!(first.contains("Show less"), "{first}");
    assert!(!first.contains("data-tooltip=\"Rust"), "{first}");
    assert!(!first.contains("Plans"), "{first}");
    let bo = row(&page, 4);
    assert!(bo.contains(">Go<"), "{bo}");
    // A search finds the posts by their tags' names, through the tags' own search and scope.
    let found = app.get("/admin/posts?search=zig").acting_as(&admin).await;
    assert_eq!(names(&found, &["Ann one", "Ann two", "Bo one"]), ["Ann one"]);
    let found = app.get("/admin/posts?search=plans").acting_as(&admin).await;
    assert!(names(&found, &["Ann one", "Ann two", "Bo one"]).is_empty());
    // Who doesn't see the tags sees "Hidden" and no count of them.
    let page = app.get("/admin/posts").acting_as(&clerk).await;
    let first = row(&page, 1);
    assert!(first.contains("Hidden"), "{first}");
    assert!(!first.contains("Rust"), "{first}");
    assert!(!first.contains(">4<"), "{first}");
    Ok(())
}

async fn tables_sort_by_aggregates(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let all = ["Ann", "Bo", "Cy"];
    let page = app.get("/admin/authors?sort=posts_count").acting_as(&admin).await;
    page.assert_ok().assert_see("href=\"/admin/authors?sort=-posts_count\"");
    assert_eq!(names(&page, &all), ["Cy", "Bo", "Ann"]);
    let page = app.get("/admin/authors?sort=-posts_count").acting_as(&admin).await;
    assert_eq!(names(&page, &all), ["Ann", "Bo", "Cy"]);
    // By the votes of the posts each author's readers see: Bo's 20 over Ann's 12, not her 112.
    let page = app.get("/admin/authors?sort=-posts_sum_votes").acting_as(&admin).await;
    assert_eq!(names(&page, &all), ["Bo", "Ann", "Cy"]);
    // Cy's total shows as 0, so it sorts as 0.
    let page = app.get("/admin/authors?sort=posts_sum_votes").acting_as(&admin).await;
    assert_eq!(names(&page, &all), ["Cy", "Ann", "Bo"]);
    // Cy has no latest post: the empty cell comes last whichever way.
    let page = app
        .get("/admin/authors?sort=posts_max_published_at")
        .acting_as(&admin)
        .await;
    assert_eq!(names(&page, &all), ["Bo", "Ann", "Cy"]);
    let page = app
        .get("/admin/authors?sort=-posts_max_published_at")
        .acting_as(&admin)
        .await;
    assert_eq!(names(&page, &all), ["Ann", "Bo", "Cy"]);
    // A many-to-many by its count.
    let page = app.get("/admin/posts?sort=-tags_count").acting_as(&admin).await;
    assert_eq!(
        names(&page, &["Ann one", "Ann two", "Bo one"]),
        ["Ann one", "Bo one", "Ann two"]
    );
    Ok(())
}

async fn the_download_holds_the_values(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let file = app.get("/admin/authors/export?sort=name").acting_as(&admin).await;
    let text = file.text();
    assert!(text.contains("Ann,2,12,2026-05-01T10:00:00Z,true\r\n"), "{text}");
    assert!(text.contains("Cy,0,0,,false\r\n"), "{text}");
    let file = app.get("/admin/posts/export").acting_as(&admin).await;
    let text = file.text();
    assert!(
        text.contains("Ann one,\"[\"\"Rust\"\",\"\"Laravel\"\",\"\"Go\"\",\"\"Zig\"\"]\",4\r\n"),
        "{text}"
    );
    Ok(())
}

async fn a_page_reads_each_aggregate_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/authors").acting_as(&admin).await.assert_ok();
    app.get("/admin/posts").acting_as(&admin).await.assert_ok();
    let few = log
        .count(app.get("/admin/authors?sort=-posts_sum_votes").acting_as(&admin))
        .await
        .1;
    let few_posts = log
        .count(app.get("/admin/posts?sort=tags_count").acting_as(&admin))
        .await
        .1;
    app.scope(async || {
        for number in 1..=48 {
            let author = create!(Author {
                name: format!("Author {number:02}")
            })
            .await?;
            let post = create!(Post {
                author_id: author.id,
                title: format!("Post {number:02}"),
                votes: number,
                published_at: Timestamp::UNIX_EPOCH,
                draft: false
            })
            .await?;
            post.tags().attach([1, 2, 3]).await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let many = log
        .count(
            app.get("/admin/authors?sort=-posts_sum_votes&per_page=50")
                .acting_as(&admin),
        )
        .await
        .1;
    let many_posts = log
        .count(app.get("/admin/posts?sort=tags_count&per_page=50").acting_as(&admin))
        .await
        .1;
    // The user, the count, the page, and one query for each of the four aggregates.
    assert_queries("a table with four aggregate columns", &few, &many, 7);
    // The user, the count, the page, the tags loaded and counted, their titles, and the count.
    assert_queries("a table with a to-many column's titles", &few_posts, &many_posts, 7);
    Ok(())
}

/// Who doesn't see the related records can't sort by them: the address's sort by their count
/// orders the table, and its download, by the key, either way.
async fn a_hidden_aggregate_sorts_by_the_key(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, _, _) = app(connection).await?;
    let clerk = blog(&app).await?;
    let all = ["Ann one", "Ann two", "Bo one"];
    for (sort, order) in [("tags_count", all), ("-tags_count", ["Bo one", "Ann two", "Ann one"])] {
        let page = app.get(format!("/admin/posts?sort={sort}")).acting_as(&clerk).await;
        page.assert_ok();
        assert_eq!(names(&page, &all), order);
        let file = app
            .get(format!("/admin/posts/export?sort={sort}"))
            .acting_as(&clerk)
            .await;
        file.assert_ok();
        let text = file.text();
        let at = |name: &str| text.find(name).unwrap_or_else(|| panic!("{name} in {text}"));
        assert!(at(order[0]) < at(order[1]) && at(order[1]) < at(order[2]), "{text}");
    }
    Ok(())
}

on_each_database! {
    aggregates_count_what_the_user_sees => "navis_aggregate_columns_1",
    titles_show_a_few_and_how_many_more => "navis_aggregate_columns_2",
    tables_sort_by_aggregates => "navis_aggregate_columns_3",
    the_download_holds_the_values => "navis_aggregate_columns_4",
    a_page_reads_each_aggregate_once => "navis_aggregate_columns_5",
    a_hidden_aggregate_sorts_by_the_key => "navis_aggregate_columns_6",
}

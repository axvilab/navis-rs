//! A record's one related record, a belongs-to's or a has-one's, is a card under its form: the
//! values the related resource's table shows, and links to the record's page and form as the
//! related resource's policy lets the user read and change it.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::db::Builder;
use laravel::model::{BelongsTo, HasMany, HasOne, create, model};
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use navis::{Form, Place, Relations, Resource, Table};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Author {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[has_many]
    pub posts: HasMany<Post>,
    #[has_one]
    pub bio: HasOne<Option<Bio>>,
}

#[model]
pub struct Post {
    pub id: i64,
    pub author_id: i64,
    pub title: String,
    #[belongs_to]
    pub author: BelongsTo<Author>,
}

#[model]
pub struct Bio {
    pub id: i64,
    pub author_id: i64,
    pub text: String,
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
    pub email: String,
}

/// Authors, with how many posts each wrote, and their bio beside the form.
pub struct Authors;

#[navis::resource(input = StoreAuthor, policy = AuthorPolicy, relations(posts, bio))]
impl Resource for Authors {
    type Model = Author;

    fn table(table: Table<Author>) -> Table<Author> {
        table
            .column(Author::name)
            .column(Author::email)
            .column(Author::posts)
            .count()
            .label("Posts")
    }

    fn relations(relations: Relations<Author>) -> Relations<Author> {
        relations.card(Author::bio).list(Author::posts)
    }
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    pub author_id: i64,
    #[validate(required)]
    pub title: String,
}

/// Posts, each with its author beside the form, edited in a drawer.
pub struct Posts;

#[navis::resource(input = StorePost, relations(author))]
impl Resource for Posts {
    type Model = Post;

    /// A scope that starts a query of its own rather than narrowing the one it gets.
    fn query(_query: Builder<Post>, _user: &User) -> Builder<Post> {
        Post::query().filter(Post::title.ne("Withdrawn"))
    }

    fn form(form: Form<Post>) -> Form<Post> {
        form.edit_in(Place::Drawer).field(Post::author_id).field(Post::title)
    }

    fn relations(relations: Relations<Post>) -> Relations<Post> {
        relations.card(Post::author)
    }
}

#[laravel::input(fills = Bio)]
#[validate(anyone)]
pub struct StoreBio {
    pub author_id: i64,
    #[validate(required)]
    pub text: String,
}

pub struct Bios;

#[navis::resource(input = StoreBio, relations(author))]
impl Resource for Bios {
    type Model = Bio;

    /// A scope that starts a query of its own rather than narrowing the one it gets.
    fn query(_query: Builder<Bio>, _user: &User) -> Builder<Bio> {
        Bio::query()
    }

    fn table(table: Table<Bio>) -> Table<Bio> {
        table
            .column(Bio::text)
            .column(Bio::author)
            .row_link(|bio| format!("/bios/{}/print", bio.id))
    }
}

/// Ann (1) with the post "Ann one" (1) and a bio; Bo (2) without either.
async fn blog(app: &Application) -> laravel::Result<User> {
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("authors", |table| {
                    table.id();
                    table.string("name");
                    table.string("email");
                })
                .await?;
            tx.schema()
                .create("posts", |table| {
                    table.id();
                    table.big_integer("author_id");
                    table.string("title");
                })
                .await?;
            tx.schema()
                .create("bios", |table| {
                    table.id();
                    table.big_integer("author_id");
                    table.string("text");
                })
                .await
        })
        .await?;
        create!(Author {
            name: "Ann",
            email: "ann@example.com"
        })
        .await?;
        create!(Author {
            name: "Bo",
            email: "bo@example.com"
        })
        .await?;
        create!(Post {
            author_id: 1,
            title: "Ann one"
        })
        .await?;
        create!(Bio {
            author_id: 1,
            text: "Sails in winter"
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

/// Posts by Ann after "Ann one", numbered from `from` to `to`.
async fn more_posts(app: &Application, from: i64, to: i64) -> laravel::Result<()> {
    app.scope(async || {
        for number in from..=to {
            create!(Post {
                author_id: 1,
                title: format!("Ann {number:02}")
            })
            .await?;
        }
        Ok(())
    })
    .await
}

/// The part of a page that is the card of `relation`.
fn card(page: &TestResponse, relation: &str) -> String {
    let text = page.text();
    let start = text
        .find(&format!("id=\"nv-card-{relation}\""))
        .unwrap_or_else(|| panic!("no card of {relation} in {text}"));
    let rest = &text[start..];
    let end = rest.find("</section>").unwrap_or(rest.len());
    rest[..end].to_owned()
}

async fn a_belongs_to_is_a_card_with_a_link(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let clerk = blog(&app).await?;
    let page = app.get("/admin/posts/1/edit").acting_as(&admin).await;
    page.assert_ok();
    let author = card(&page, "author");
    // The values of the authors' table, under their headings, and a link to Ann's form.
    assert!(author.contains("<dt>Name</dt>") && author.contains(">Ann<"), "{author}");
    assert!(author.contains(">ann@example.com<"), "{author}");
    assert!(author.contains("<dt>Posts</dt>") && author.contains(">1<"), "{author}");
    assert!(author.contains("href=\"/admin/authors/1/edit\""), "{author}");
    // And to her page, which her name leads to as well, as a row's click would.
    assert!(author.contains(">View<"), "{author}");
    assert!(author.matches("href=\"/admin/authors/1\"").count() == 2, "{author}");
    // Not for whoever may neither read nor change Ann.
    let page = app.get("/admin/posts/1/edit").acting_as(&clerk).await;
    page.assert_ok();
    let author = card(&page, "author");
    assert!(author.contains(">Ann<"), "{author}");
    assert!(!author.contains("/admin/authors/1"), "{author}");
    // Ann's form, opened from the card, leads back to the post.
    app.get("/admin/authors/1/edit")
        .acting_as(&admin)
        .header("Referer", "http://localhost/admin/posts/1/edit")
        .await
        .assert_ok()
        .assert_see("href=\"/admin/posts/1/edit\"");
    // A card has no page of its own.
    app.get("/admin/related/posts/1/author")
        .acting_as(&admin)
        .await
        .assert_status(404);
    Ok(())
}

async fn a_has_one_is_a_card_without_its_way_back(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let page = app.get("/admin/authors/1/edit").acting_as(&admin).await;
    page.assert_ok();
    let bio = card(&page, "bio");
    assert!(bio.contains(">Sails in winter<"), "{bio}");
    // The bio's author is the record the card is under.
    assert!(!bio.contains("<dt>Author</dt>"), "{bio}");
    assert!(bio.contains("href=\"/admin/bios/1/edit\""), "{bio}");
    assert!(bio.contains("href=\"/admin/bios/1\""), "{bio}");
    // The cards come before the lists.
    let text = page.text();
    let at = |needle: &str| text.find(needle).unwrap_or(usize::MAX);
    assert!(at("id=\"nv-card-bio\"") < at("nv-related-posts-heading"), "{text}");
    // In an area the script takes over from the page a change in a list brings back.
    page.assert_see("<div class=\"nv-cards\" id=\"nv-related-cards\" data-related-cards>");
    // Without a bio, the card says so.
    let page = app.get("/admin/authors/2/edit").acting_as(&admin).await;
    page.assert_ok();
    let bio = card(&page, "bio");
    assert!(bio.contains(">None<"), "{bio}");
    Ok(())
}

/// The post's form reads its author's card with the authors' table's own queries: as many
/// with fifty posts by Ann as with one.
async fn a_card_reads_its_record_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let log = QueryLog::listen(&app).await;
    blog(&app).await?;
    // What the first rows say about the columns, once per application.
    app.get("/admin/authors").acting_as(&admin).await.assert_ok();
    app.get("/admin/posts").acting_as(&admin).await.assert_ok();
    let page = async || {
        let (page, queries) = log.count(app.get("/admin/posts/1/edit").acting_as(&admin)).await;
        page.assert_ok();
        queries
    };
    let few = page().await;
    more_posts(&app, 10, 59).await?;
    let many = page().await;
    // The post; the form's picker of authors: their count and all; the card: the author and
    // the count of the author's posts. A card reads one record: no count of them.
    assert_queries("the edit page with a card", &few, &many, 5);
    Ok(())
}

/// A record's own page reads the record once, its columns' counts with it, and its cards and
/// related lists as its form's page does: as many queries with fifty posts as with one.
async fn a_record_page_reads_its_record_once(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    let log = QueryLog::listen(&app).await;
    blog(&app).await?;
    // What the first rows say about the columns, once per application.
    app.get("/admin/authors").acting_as(&admin).await.assert_ok();
    app.get("/admin/posts").acting_as(&admin).await.assert_ok();
    app.get("/admin/bios").acting_as(&admin).await.assert_ok();
    let page = async |address: &str| {
        let (page, queries) = log.count(app.get(address).acting_as(&admin)).await;
        page.assert_ok();
        queries
    };
    let few = page("/admin/authors/1").await;
    let form = page("/admin/authors/1/edit").await;
    more_posts(&app, 10, 59).await?;
    let many = page("/admin/authors/1").await;
    // Ann with her count of posts; the bio's card; the posts' list: its count and its page.
    assert_queries("the record's own page", &few, &many, 4);
    // Its form's page reads the same, the record without the count.
    assert_eq!(few.len(), form.len(), "{few:#?}\n{form:#?}");
    Ok(())
}

/// A related resource's scope that starts a query of its own still shows only the record's own
/// related records: Bo has no bio and no posts, whatever Ann has.
async fn a_scope_of_its_own_keeps_to_the_record(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let page = app.get("/admin/authors/2/edit").acting_as(&admin).await;
    page.assert_ok();
    let bio = card(&page, "bio");
    assert!(bio.contains(">None<") && !bio.contains("Sails in winter"), "{bio}");
    page.assert_dont_see("Ann one");
    app.get("/admin/related/authors/2/posts")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_dont_see("Ann one");
    // Ann's are hers.
    app.get("/admin/authors/1/edit")
        .acting_as(&admin)
        .await
        .assert_see("Sails in winter")
        .assert_see("Ann one");
    Ok(())
}

/// A record with cards or related lists opens on a page of its own, though its form edits in a
/// drawer: a drawer has no room for them.
async fn a_record_with_cards_opens_on_its_own_page(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    app.get("/admin/posts")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("href=\"/admin/posts/1/edit\" hx-get=\"/admin/posts/1/edit\" hx-target=\"#nv-overlay\"")
        .assert_dont_see("hx-get=\"/admin/posts/1\"");
    Ok(())
}

async fn a_cards_first_value_leads_where_a_rows_click_does(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin, _) = app(connection).await?;
    blog(&app).await?;
    let page = app.get("/admin/authors/1/edit").acting_as(&admin).await;
    page.assert_ok();
    let bio = card(&page, "bio");
    // The bios' table sends a row's click to its `row_link`: so does the card's first value, while
    // its buttons still lead to the bio's page and form.
    assert!(
        bio.contains("<a class=\"nv-cell-link\" href=\"/bios/1/print\" hx-boost=\"false\"><span class=\"nv-cell-text\">Sails in winter</span></a>"),
        "{bio}"
    );
    assert!(bio.contains("href=\"/admin/bios/1\""), "{bio}");
    assert!(bio.contains("href=\"/admin/bios/1/edit\""), "{bio}");
    Ok(())
}

on_each_database! {
    a_cards_first_value_leads_where_a_rows_click_does => "navis_related_cards_7",
    a_belongs_to_is_a_card_with_a_link => "navis_related_cards_1",
    a_has_one_is_a_card_without_its_way_back => "navis_related_cards_2",
    a_card_reads_its_record_once => "navis_related_cards_3",
    a_scope_of_its_own_keeps_to_the_record => "navis_related_cards_4",
    a_record_page_reads_its_record_once => "navis_related_cards_5",
    a_record_with_cards_opens_on_its_own_page => "navis_related_cards_6",
}

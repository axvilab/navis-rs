//! The relations a resource names in its attribute: every kind is read from the model's own
//! method, a belongs-to gives the form its key's field, and the relation back is found from the
//! related resource, or named with `by` where there are two.
mod support;

use laravel::config::database::ConnectionConfig;
use laravel::model::{
    BelongsTo, BelongsToMany, HasMany, MorphMany, MorphTo, MorphType, create, join_row, model, morph,
};
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use navis::{Form, Resource};
use support::{QueryLog, User, app, assert_queries, on_each_database};

#[model]
pub struct Post {
    pub id: i64,
    pub user_id: i64,
    pub title: String,
    #[belongs_to(foreign_key = "user_id")]
    pub author: BelongsTo<User>,
    #[has_many]
    pub comments: HasMany<Comment>,
    #[belongs_to_many]
    pub tags: BelongsToMany<Tag, PostTag>,
    #[morph_many(Image::imageable)]
    pub images: MorphMany<Image>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// A comment belongs to its post, and may be pinned on another: two relations back to `Post`.
#[model]
pub struct Comment {
    pub id: i64,
    pub post_id: i64,
    pub pinned_post_id: Option<i64>,
    pub body: String,
    #[belongs_to]
    pub post: BelongsTo<Post>,
    #[belongs_to(foreign_key = "pinned_post_id")]
    pub pinned_on: BelongsTo<Option<Post>>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[model]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

#[join_row]
pub struct PostTag {
    #[default]
    pub pinned: bool,
}

#[morph]
pub enum Imageable {
    Post(Post),
}

#[model]
pub struct Image {
    pub id: i64,
    pub path: String,
    pub imageable_type: MorphType<Imageable>,
    pub imageable_id: i64,
    #[morph_to]
    pub imageable: MorphTo<Imageable>,
}

#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    #[validate(required)]
    pub title: String,
    pub user_id: i64,
    #[fill(skip)]
    pub tags: Vec<i64>,
}

pub struct Posts;

#[navis::resource(input = StorePost, relations(author, comments(by = Comment::post), images), sync(tags(join = PostTag)))]
impl Resource for Posts {
    type Model = Post;

    fn form(form: Form<Post>) -> Form<Post> {
        form.field(Post::title).field(Post::author)
    }
}

pub struct Users;

#[navis::resource]
impl Resource for Users {
    type Model = User;
}

pub struct Comments;

#[navis::resource(relations(post, pinned_on))]
impl Resource for Comments {
    type Model = Comment;
    const IN_MENU: bool = false;
}

pub struct Tags;

#[navis::resource]
impl Resource for Tags {
    type Model = Tag;
}

pub struct Images;

#[navis::resource(relations(imageable))]
impl Resource for Images {
    type Model = Image;
    const IN_MENU: bool = false;
}

/// The blog's tables and `count` posts by the admin.
async fn blog(connection: ConnectionConfig, count: i64) -> laravel::Result<(Application, User)> {
    let (app, admin, _) = app(connection).await?;
    app.scope(async || {
        laravel::db::transaction(async |tx| {
            tx.schema()
                .create("posts", |table| {
                    table.id();
                    table.big_integer("user_id");
                    table.string("title");
                    table.timestamps();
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
                    table.boolean("pinned").default(false);
                })
                .await?;
            tx.schema()
                .create("comments", |table| {
                    table.id();
                    table.big_integer("post_id");
                    table.big_integer("pinned_post_id").nullable();
                    table.string("body");
                    table.timestamps();
                })
                .await?;
            tx.schema()
                .create("images", |table| {
                    table.id();
                    table.string("path");
                    table.string("imageable_type");
                    table.big_integer("imageable_id");
                })
                .await
        })
        .await?;
        create!(Tag { name: "Rust" }).await?;
        more_posts(admin.id, 1, count).await?;
        // A comment and an image, whose lists learn their columns from them once.
        create!(Comment {
            post_id: 1,
            body: "First"
        })
        .await?;
        create!(Image {
            path: "a.png",
            imageable_type: MorphType::<Imageable>::parse("post").expect("a post's type"),
            imageable_id: 1
        })
        .await
        .map(|_| ())
    })
    .await?;
    Ok((app, admin))
}

/// Posts numbered `from` to `to` by the user `author`.
async fn more_posts(author: i64, from: i64, to: i64) -> laravel::Result<()> {
    for number in from..=to {
        create!(Post {
            user_id: author,
            title: format!("Post {number:02}")
        })
        .await?;
    }
    Ok(())
}

async fn a_belongs_to_is_the_field_of_its_key(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, 1).await?;
    app.get("/admin/posts/1/edit")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see_in_order(&[">Title<", ">Author<", "name=\"user_id\""]);
    app.post("/admin/posts/1")
        .acting_as(&admin)
        .form([("title", "Renamed"), ("user_id", &admin.id.to_string())])
        .await
        .assert_redirect();
    app.assert_database_has("posts", serde_json::json!({ "id": 1, "title": "Renamed" }))
        .await;
    Ok(())
}

/// Naming relations adds one query to the list, the authors' titles in its generated column,
/// the author's picker two to the form, the tags' field three, and the lists of comments and
/// images two each: as many with fifty posts as with three.
async fn relations_add_no_queries(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, 3).await?;
    let log = QueryLog::listen(&app).await;
    app.get("/admin/posts").acting_as(&admin).await.assert_ok();
    app.get("/admin/users").acting_as(&admin).await.assert_ok();
    app.get("/admin/posts/1/edit").acting_as(&admin).await.assert_ok();
    let count = async || {
        let (list, list_queries) = log.count(app.get("/admin/posts").acting_as(&admin)).await;
        list.assert_ok();
        let (edit, edit_queries) = log.count(app.get("/admin/posts/1/edit").acting_as(&admin)).await;
        edit.assert_ok();
        (list_queries, edit_queries)
    };
    let (few_list, few_edit) = count().await;
    app.scope(async || more_posts(admin.id, 4, 50).await).await?;
    let (many_list, many_edit) = count().await;
    // The count, the page and the authors.
    assert_queries("the list", &few_list, &many_list, 3);
    // The record, then the author's picker: how many users, and the users; then the tags' field:
    // the post's tags, how many tags, and the tags; then the comments' and images' lists: how
    // many, and the page.
    assert_queries("the edit page", &few_edit, &many_edit, 10);
    Ok(())
}

/// A table and a record's page made from the model show what a morph-to leads to in one value, not
/// the two columns that hold it.
async fn a_made_table_shows_a_morph_to(connection: ConnectionConfig) -> laravel::Result<()> {
    let (app, admin) = blog(connection, 1).await?;
    for page in ["/admin/images", "/admin/images/1"] {
        // The table learns its columns from a row.
        let page = app.get(page).acting_as(&admin).await.assert_ok().text();
        assert!(page.contains("Post · ") && page.contains(">Imageable"), "{page}");
        assert!(
            !page.contains("Imageable type") && !page.contains("Imageable id"),
            "{page}"
        );
    }
    Ok(())
}

/// Each relation's kind comes from the model's method: a query of one model that sets a column
/// is a belongs-to, one that doesn't is owned, a `ManyToMany` is many-to-many, and a query of a
/// `#[morph]` enum is a morph-to.
#[test]
fn each_kind_is_read_from_its_method() {
    use navis::__private::Relating;
    let posts = format!("{:?}", Posts::declared());
    for kind in [
        "name: \"author\"",
        "BelongsTo { foreign_key: \"user_id\", owner: None }",
        "name: \"comments\"",
        "Owned { by: Some(",
        "name: \"images\"",
        "Owned { by: None, through: false }",
        "name: \"tags\"",
        "ManyToMany { join: Some(\"post_tag\"), synced: true }",
    ] {
        assert!(posts.contains(kind), "{kind} in {posts}");
    }
    let images = format!("{:?}", Images::declared());
    assert!(
        images.contains("MorphTo { type_column: \"imageable_type\", id_column: \"imageable_id\" }"),
        "{images}"
    );
}

on_each_database! {
    a_made_table_shows_a_morph_to => "navis_relations_morph",
    a_belongs_to_is_the_field_of_its_key => "navis_relations_1",
    relations_add_no_queries => "navis_relations_2",
}

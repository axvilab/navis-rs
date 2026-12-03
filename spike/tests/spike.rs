use laravel::config::database::ConnectionConfig;
use laravel::db::AnyTransaction;
use laravel::model::{BelongsTo, HasMany, Model, create, model};
use laravel::time::Timestamp;
use laravel::prelude::*;
use laravel::testing::prelude::*;
use navis_spike::{column_types, create_from, delete, list, ops, resources, update_by_name};

#[model]
pub struct User {
    pub id: i64,
    pub name: String,
    #[has_many]
    pub posts: HasMany<Post>,
}

#[model]
pub struct Post {
    pub id: i64,
    pub user_id: i64,
    pub title: String,
    pub body: Option<String>,
    #[default]
    pub published: bool,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

/// The app's validated input for a post: the only columns a form may write.
#[laravel::input(fills = Post)]
#[validate(anyone)]
pub struct StorePost {
    #[validate(required, max_length(100))]
    title: String,
    body: Option<String>,
    user_id: i64,
}

pub struct Users;
pub struct Posts;
ops!(Users, User);
ops!(Posts, Post);

async fn tables(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("users", |table| {
            table.id();
            table.string("name");
        })
        .await?;
    tx.schema()
        .create("posts", |table| {
            table.id();
            table.foreign_id("user_id").constrained();
            table.string("title");
            table.text("body").nullable();
            table.boolean("published").default(false);
            table.timestamps();
        })
        .await
}

#[tokio::test]
async fn an_admin_can_work_with_any_model_through_documented_api() -> laravel::Result<()> {
    let mut connection = ConnectionConfig::new("sqlite::memory:");
    connection.max_connections = 1;
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_config(move |config, _| {
            config.database.default = "app".into();
            config.database.add_connection("app", connection);
        })
        .create();

    app.scope(async || {
        laravel::db::transaction(async |tx| tables(tx).await).await?;

        // Q3: both resources are discovered without a manual list.
        let mut names: Vec<_> = resources().iter().map(|r| r.name).collect();
        names.sort_unstable();
        assert_eq!(names, ["Posts", "Users"]);
        let posts = resources().into_iter().find(|r| r.name == "Posts").unwrap();
        assert_eq!((posts.table)(), "posts");
        assert_eq!(
            (posts.columns)(),
            ["id", "user_id", "title", "body", "published", "created_at", "updated_at"]
        );

        // Q1: column types for an empty create form come from the database.
        let types = column_types::<Post>().await?;
        let of = |name: &str| types.iter().find(|(n, ..)| n == name).cloned().unwrap();
        assert!(of("title").1.to_lowercase().contains("char") || of("title").1.to_lowercase().contains("text"));
        assert!(of("body").2, "body is nullable");
        assert!(!of("title").2);
        // META says which columns a create must set.
        let required: Vec<_> = Post::META.columns.iter().filter(|f| f.required).map(|f| f.name).collect();
        assert_eq!(required, ["user_id", "title"]);
        // Q4: META links a foreign key to its relation.
        let user_id = Post::META.columns.iter().find(|f| f.name == "user_id").unwrap();
        assert_eq!(user_id.relations, ["user"]);

        // Q2: typed create through the app's input struct, generic over the model.
        let ann = create!(User { name: "Ann" }).await?;
        let post: Post = create_from(StorePost {
            title: "Hello".into(),
            body: None,
            user_id: ann.id,
        })
        .await?;
        assert_eq!(post.title, "Hello");
        assert!(post.created_at.is_some(), "timestamps are set as for any create");

        // Q2: dynamic update by column name, then a generic list read through META.
        assert_eq!(update_by_name::<Post>(post.id, "title", "Hello again".into()).await?, 1);
        let rows = list::<Posts>().await?;
        assert_eq!(rows.len(), 1);
        assert!(rows[0][2].contains("Hello again"), "{:?}", rows[0]);

        // Q4: relations load through the generic query too.
        let with_user = Post::query().with(Post::user).get().await?;
        assert_eq!(with_user[0].user.name, "Ann");

        // Q2: delete through the model, so hooks and events run.
        assert!(delete::<Posts>(post.id).await?);
        assert!(!delete::<Posts>(post.id).await?);
        assert!(list::<Posts>().await?.is_empty());
        Ok::<_, laravel::Error>(())
    })
    .await
}

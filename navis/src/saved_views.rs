//! The views users save of the lists: a name, what the list's address says, and the columns shown.
//! Everything here is asked for one user's own views.

use laravel::db::{self, Condition, col, values};

use crate::user::PanelUser;

const TABLE: &str = "navis_views";

/// The longest name, and address of a list, a view keeps.
pub(crate) const LONGEST_NAME: usize = 60;
pub(crate) const LONGEST_STATE: usize = 2000;

/// How many views of one list a user may have.
pub(crate) const MOST: usize = 50;

/// Makes the table of the views users save, for [`Panel::saved_views`](crate::Panel::saved_views).
/// Goes alone in a migration's file:
///
/// ```ignore
/// // database/migrations/2026_12_25_000001_create_navis_views_table.rs
/// navis::views_table!();
/// ```
#[macro_export]
macro_rules! views_table {
    () => {
        pub async fn migrate(tx: &mut ::laravel::db::Transaction<'_>) -> ::laravel::Result<()> {
            tx.schema()
                .create("navis_views", |table| {
                    table.id();
                    table.string("user_key");
                    table.string("resource");
                    table.string("name");
                    table.text("state");
                    table.text("columns").nullable();
                    table.boolean("is_default").default(false);
                    table.boolean("is_shared").default(false);
                    table.timestamp("created_at");
                    table.timestamp("updated_at");

                    table.index(["user_key", "resource"]);
                    table.index(["resource", "is_shared"]);
                })
                .await
        }
    };
}

/// A view as the table holds it.
#[derive(Clone, Debug, db::FromRow)]
pub(crate) struct SavedView {
    pub id: i64,
    pub name: String,
    /// The list's address without its page: `status=draft&sort=-price_cents`.
    pub state: String,
    /// The columns chosen, as their cookie keeps them; `None` for the table's own.
    pub columns: Option<String>,
    /// The list opens with it.
    pub is_default: bool,
}

/// What a view keeps of a list.
pub(crate) struct Shown {
    pub state: String,
    pub columns: Option<String>,
}

fn of<U: PanelUser>(user: &U, resource: &str) -> laravel::Result<Condition> {
    Ok(col("user_key").eq(crate::bell::key_of(user)?) & col("resource").eq(resource.to_owned()))
}

/// The user's views of the list, by name.
pub(crate) async fn list<U: PanelUser>(user: &U, resource: &str) -> laravel::Result<Vec<SavedView>> {
    let mut views: Vec<SavedView> = db::table(TABLE).filter(of(user, resource)?).get().await?;
    views.sort_by_key(|view| (view.name.to_lowercase(), view.id));
    Ok(views)
}

pub(crate) async fn find<U: PanelUser>(user: &U, resource: &str, id: i64) -> laravel::Result<Option<SavedView>> {
    db::table(TABLE)
        .filter(of(user, resource)?)
        .filter(col("id").eq(id))
        .first()
        .await
}

/// The view the user has the list open with.
pub(crate) async fn default<U: PanelUser>(user: &U, resource: &str) -> laravel::Result<Option<SavedView>> {
    db::table(TABLE)
        .filter(of(user, resource)?)
        .filter(col("is_default").eq(true))
        .first()
        .await
}

/// Has the list open with the view `id`, or as it does by itself.
pub(crate) async fn open_with<U: PanelUser>(user: &U, resource: &str, id: Option<i64>) -> laravel::Result<()> {
    db::transaction(async |_| {
        let own = db::table(TABLE).filter(of(user, resource)?);
        own.update(values! { is_default: false }).await?;
        if let Some(id) = id {
            let view = db::table(TABLE).filter(of(user, resource)?).filter(col("id").eq(id));
            view.update(values! { is_default: true }).await?;
        }
        Ok(())
    })
    .await
}

/// Saves a new view, and gives its id.
pub(crate) async fn save<U: PanelUser>(user: &U, resource: &str, name: &str, shown: Shown) -> laravel::Result<i64> {
    let now = laravel::now().timestamp();
    db::table(TABLE)
        .insert_get_id(
            values! {
                user_key: crate::bell::key_of(user)?,
                resource: resource.to_owned(),
                name: name.to_owned(),
                state: shown.state,
                columns: shown.columns,
                is_default: false,
                is_shared: false,
                created_at: now,
                updated_at: now,
            },
            "id",
        )
        .await
}

pub(crate) async fn rename<U: PanelUser>(user: &U, resource: &str, id: i64, name: &str) -> laravel::Result<()> {
    let changed = values! { name: name.to_owned(), updated_at: laravel::now().timestamp() };
    let view = db::table(TABLE).filter(of(user, resource)?).filter(col("id").eq(id));
    view.update(changed).await?;
    Ok(())
}

/// Has the view keep the list as it is shown now.
pub(crate) async fn replace<U: PanelUser>(user: &U, resource: &str, id: i64, shown: Shown) -> laravel::Result<()> {
    let changed = values! {
        state: shown.state,
        columns: shown.columns,
        updated_at: laravel::now().timestamp(),
    };
    let view = db::table(TABLE).filter(of(user, resource)?).filter(col("id").eq(id));
    view.update(changed).await?;
    Ok(())
}

pub(crate) async fn delete<U: PanelUser>(user: &U, resource: &str, id: i64) -> laravel::Result<()> {
    db::table(TABLE)
        .filter(of(user, resource)?)
        .filter(col("id").eq(id))
        .delete()
        .await?;
    Ok(())
}

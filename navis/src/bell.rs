//! The notices kept for a user, which the bell of the top bar lists: their table, and reading,
//! marking and keeping them. Everything here is asked for one user's own notices.

use laravel::db::{self, Condition, col, values};
use laravel::time::{Timestamp, ToSpan};
use serde_json::Value;

use crate::shell::Notice;
use crate::user::PanelUser;

const TABLE: &str = "navis_notices";

/// How many the bell's list shows, and a page of all of them.
pub(crate) const LATEST: u64 = 8;
pub(crate) const PER_PAGE: u64 = 25;

/// How many days a notice is kept once it was read, and one nobody read.
const READ_FOR: i64 = 30;
const UNREAD_FOR: i64 = 90;

/// Makes the table of the notices [`Notice::keep_for`](crate::Notice::keep_for) keeps. Goes alone
/// in a migration's file:
///
/// ```ignore
/// // database/migrations/2026_12_24_000001_create_navis_notices_table.rs
/// navis::notices_table!();
/// ```
#[macro_export]
macro_rules! notices_table {
    () => {
        pub async fn migrate(tx: &mut ::laravel::db::Transaction<'_>) -> ::laravel::Result<()> {
            tx.schema()
                .create("navis_notices", |table| {
                    table.id();
                    table.string("user_key");
                    table.long_text("notice");
                    table.timestamp("read_at").nullable();
                    table.timestamp("created_at");

                    table.index(["user_key", "read_at"]);
                })
                .await
        }
    };
}

/// A notice as the table holds it.
#[derive(db::FromRow)]
struct Row {
    id: i64,
    notice: String,
    read_at: Option<Timestamp>,
    created_at: Timestamp,
}

/// A notice kept for a user.
pub(crate) struct Kept {
    pub id: i64,
    pub notice: Notice,
    pub is_read: bool,
    pub at: Timestamp,
}

/// Whose a notice is, as the table holds it: `User:5`. With the type's name, so that two types of
/// users who may enter a panel never share notices; without its path, so that the type may move.
pub(crate) fn key_of<U: PanelUser>(user: &U) -> laravel::Result<String> {
    let path = std::any::type_name::<U>();
    let name = path.rsplit("::").next().unwrap_or(path);
    Ok(match serde_json::to_value(user.auth_id())? {
        Value::String(id) => format!("{name}:{id}"),
        id => format!("{name}:{id}"),
    })
}

fn of<U: PanelUser>(user: &U) -> laravel::Result<Condition> {
    Ok(col("user_key").eq(key_of(user)?))
}

/// Keeps `notice` for `user`, and lets go of the old ones they have.
pub(crate) async fn keep<U: PanelUser>(user: &U, notice: &Notice) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    db::table(TABLE)
        .insert(values! {
            user_key: key_of(user)?,
            notice: serde_json::to_string(notice)?,
            created_at: now,
        })
        .await?;
    // The notice is kept whatever becomes of the old ones.
    if let Err(error) = forget_old(user, now).await {
        tracing::warn!("Navis: old notices weren't deleted: {error}");
    }
    Ok(())
}

/// Deletes the user's old notices. They are looked up first and deleted by id: a `DELETE` over the
/// user's rows would make transactions that keep notices for the same user wait for each other.
async fn forget_old<U: PanelUser>(user: &U, now: Timestamp) -> laravel::Result<()> {
    let before = |days: i64| now.checked_sub((days * 24).hours());
    let old: Vec<Row> = db::table(TABLE)
        .filter(of(user)?)
        .filter(col("read_at").lt(before(READ_FOR)?) | col("created_at").lt(before(UNREAD_FOR)?))
        .limit(100)
        .get()
        .await?;
    if !old.is_empty() {
        let ids: Vec<i64> = old.iter().map(|row| row.id).collect();
        db::table(TABLE).filter(col("id").is_in(ids)).delete().await?;
    }
    Ok(())
}

/// How many of the user's notices aren't read.
pub(crate) async fn unread<U: PanelUser>(user: &U) -> laravel::Result<u64> {
    db::table(TABLE)
        .filter(of(user)?)
        .filter(col("read_at").is_null())
        .count()
        .await
}

/// The user's notices, the latest first, from before the one with the id `before`.
pub(crate) async fn list<U: PanelUser>(user: &U, before: Option<i64>, most: u64) -> laravel::Result<Vec<Kept>> {
    let mut rows = db::table(TABLE).filter(of(user)?);
    if let Some(before) = before {
        rows = rows.filter(col("id").lt(before));
    }
    let rows: Vec<Row> = rows.order_by(col("id").desc()).limit(most).get().await?;
    rows.into_iter().map(Row::read).collect()
}

/// The user's notice with this id.
pub(crate) async fn find<U: PanelUser>(user: &U, id: i64) -> laravel::Result<Option<Kept>> {
    let row: Option<Row> = db::table(TABLE)
        .filter(of(user)?)
        .filter(col("id").eq(id))
        .first()
        .await?;
    row.map(Row::read).transpose()
}

/// Marks the user's notice with this id as read, or all of them.
pub(crate) async fn mark_read<U: PanelUser>(user: &U, id: Option<i64>) -> laravel::Result<()> {
    let mut rows = db::table(TABLE).filter(of(user)?).filter(col("read_at").is_null());
    if let Some(id) = id {
        rows = rows.filter(col("id").eq(id));
    }
    rows.update(values! { read_at: laravel::now().timestamp() }).await?;
    Ok(())
}

impl Row {
    fn read(self) -> laravel::Result<Kept> {
        Ok(Kept {
            id: self.id,
            notice: serde_json::from_str(&self.notice)?,
            is_read: self.read_at.is_some(),
            at: self.created_at,
        })
    }
}

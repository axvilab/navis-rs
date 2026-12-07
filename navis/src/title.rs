//! What names a record when its resource gives no title: besides the columns that usually name
//! one, the first column the table keeps unique, such as an order's number. The model doesn't
//! say which columns are unique, so the panel asks the database on its first request.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock, PoisonError, RwLock};

use laravel::http::{Next, Request, Response, middleware};
use laravel::model::Model;

use crate::panel::Settings;

/// By table: the first of the model's columns, in its order, that a unique index covers by
/// itself, or `None` when no column is.
fn unique_columns() -> &'static RwLock<HashMap<&'static str, Option<&'static str>>> {
    static UNIQUE: OnceLock<RwLock<HashMap<&'static str, Option<&'static str>>>> = OnceLock::new();
    UNIQUE.get_or_init(RwLock::default)
}

/// The model's first unique column, once [`learn`] has asked the database.
pub(crate) fn unique_column<M: Model>() -> Option<&'static str> {
    let known = unique_columns().read().unwrap_or_else(PoisonError::into_inner);
    known.get(M::META.table).copied().flatten()
}

/// Asks the database for the model's table's indexes. Never the key, and never a column whose
/// name says it holds a secret.
pub(crate) async fn learn<M: Model>() -> laravel::Result<()> {
    let table = M::META.table;
    let connection = match M::META.connection {
        Some(name) => laravel::db::connection(name)?,
        None => laravel::db::default_connection()?,
    };
    let indexes = connection.schema().indexes(table).await?;
    let unique = M::META
        .columns
        .iter()
        .map(|column| column.name)
        .filter(|name| *name != M::META.key.name() && !crate::table::list::is_secret(name))
        .find(|name| {
            indexes
                .iter()
                .any(|index| index.unique && !index.primary && index.columns.len() == 1 && index.columns[0] == *name)
        });
    unique_columns()
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(table, unique);
    Ok(())
}

/// Learns the unique columns of every resource's table on the panel's first request. When the
/// database can't describe a table now, the next request asks again; titles fall back to the
/// key meanwhile.
#[middleware]
pub(crate) async fn learn_titles(request: Request, next: Next, settings: Arc<Settings>) -> Response {
    if !settings.titles_learned.load(Ordering::Relaxed) {
        let mut learned = true;
        for resource in settings.resources.values() {
            if let Err(error) = resource.learn_title().await {
                learned = false;
                tracing::debug!(
                    "Navis: could not read the indexes of `{}`: {error}",
                    resource.info().plural
                );
            }
        }
        settings.titles_learned.store(learned, Ordering::Relaxed);
    }
    next.run(request).await
}

//! What names a record when its resource gives no title: besides the columns that usually name
//! one, the first column the table keeps unique, such as an order's number. The model doesn't
//! say which columns are unique, so the panel asks the database on its first request.

use std::any::TypeId;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

use laravel::http::{Next, Request, Response, middleware};
use laravel::model::Model;

use crate::panel::Settings;

/// A table on a connection: the connection's name, or `None` for the default one, and the table's.
type TableOn = (Option<&'static str>, &'static str);

/// By table: the model's columns, in its order, that a unique index covers by itself. Two
/// connections may each have a table of the same name.
fn unique_columns() -> &'static RwLock<HashMap<TableOn, Vec<&'static str>>> {
    static UNIQUE: OnceLock<RwLock<HashMap<TableOn, Vec<&'static str>>>> = OnceLock::new();
    UNIQUE.get_or_init(RwLock::default)
}

/// The model's table on its connection.
fn table_on<M: Model>() -> TableOn {
    (M::META.connection, M::META.table)
}

/// The model's first unique column, once [`learn`] has asked the database.
pub(crate) fn unique_column<M: Model>() -> Option<&'static str> {
    known_unique_columns::<M>()?.first().copied()
}

fn known_unique_columns<M: Model>() -> Option<Vec<&'static str>> {
    let known = unique_columns().read().unwrap_or_else(PoisonError::into_inner);
    known.get(&table_on::<M>()).cloned()
}

/// The model's columns that a unique index covers by itself. Asks the database when nobody has.
pub(crate) async fn unique_columns_of<M: Model>() -> laravel::Result<Vec<&'static str>> {
    if let Some(known) = known_unique_columns::<M>() {
        return Ok(known);
    }
    learn::<M>().await?;
    Ok(known_unique_columns::<M>().unwrap_or_default())
}

/// By model: its columns that `.allowed(..)` keeps from some users, which no default title shows:
/// a title is worked out from the record alone, for everyone alike.
fn guarded_columns() -> &'static RwLock<HashMap<TypeId, HashSet<&'static str>>> {
    static GUARDED: OnceLock<RwLock<HashMap<TypeId, HashSet<&'static str>>>> = OnceLock::new();
    GUARDED.get_or_init(RwLock::default)
}

/// Keeps the model's columns `names` out of its records' default titles.
pub(crate) fn guard<M: Model>(names: impl IntoIterator<Item = &'static str>) {
    let names: HashSet<&'static str> = names.into_iter().collect();
    if !names.is_empty() {
        let mut guarded = guarded_columns().write().unwrap_or_else(PoisonError::into_inner);
        guarded.entry(TypeId::of::<M>()).or_default().extend(names);
    }
}

/// Whether a default title leaves the model's column `name` out.
pub(crate) fn is_guarded<M: Model>(name: &str) -> bool {
    let guarded = guarded_columns().read().unwrap_or_else(PoisonError::into_inner);
    guarded
        .get(&TypeId::of::<M>())
        .is_some_and(|names| names.contains(name))
}

/// The connection a model's table is on.
pub(crate) fn connection_of<M: Model>() -> laravel::Result<laravel::db::Connection> {
    match M::META.connection {
        Some(name) => laravel::db::connection(name),
        None => laravel::db::default_connection(),
    }
}

/// Asks the database for the model's table's indexes. Never the key, and never a column whose
/// name says it holds a secret.
pub(crate) async fn learn<M: Model>() -> laravel::Result<()> {
    let table = M::META.table;
    let indexes = connection_of::<M>()?.schema().indexes(table).await?;
    let covers = |name: &str| {
        indexes
            .iter()
            .any(|index| index.unique && !index.primary && index.columns.len() == 1 && index.columns[0] == name)
    };
    let names = M::META.columns.iter().map(|column| column.name);
    let unique = names
        .filter(|name| *name != M::META.key.name() && !crate::table::list::is_secret(name) && covers(name))
        .collect();
    unique_columns()
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(table_on::<M>(), unique);
    Ok(())
}

/// How long a table that couldn't be described waits before it is asked again, in seconds.
const RETRY_SECONDS: i64 = 5 * 60;

/// Which resources' tables a panel has described.
#[derive(Default)]
pub(crate) struct Learning {
    /// Every one of them.
    done: AtomicBool,
    /// One request asks at a time; the others go on with titles by key meanwhile.
    asking: AtomicBool,
    asked: Mutex<Asked>,
}

#[derive(Default)]
struct Asked {
    /// The resources whose tables were described.
    learned: HashSet<String>,
    /// Those whose failure was reported: a warning once, then only in the debug log.
    warned: HashSet<String>,
    /// When to ask again about those that failed, as a Unix time in seconds.
    retry_at: i64,
}

/// Learns the unique columns of every resource's table on the panel's first request. A table
/// the database can't describe now is asked about again a few minutes later, not on every
/// request, and the others aren't asked again; its titles fall back to the key meanwhile.
#[middleware]
pub(crate) async fn learn_titles(request: Request, next: Next, settings: Arc<Settings>) -> Response {
    let titles = &settings.titles;
    if !titles.done.load(Ordering::Relaxed)
        && titles
            .asking
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
    {
        let _asking = Asking(&titles.asking);
        learn_due(&settings).await;
    }
    next.run(request).await
}

/// Held by the request that describes the tables. Dropped with it when the visitor leaves
/// meanwhile, so the next request asks.
struct Asking<'a>(&'a AtomicBool);

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Describes the tables not described yet, when it is time to ask.
async fn learn_due(settings: &Settings) {
    let titles = &settings.titles;
    let now = laravel::now().timestamp().as_second();
    let lock = || titles.asked.lock().unwrap_or_else(PoisonError::into_inner);
    if now < lock().retry_at {
        return;
    }
    let mut failed = false;
    for (slug, resource) in &settings.resources {
        if lock().learned.contains(slug) {
            continue;
        }
        match resource.learn_title().await {
            Ok(()) => {
                lock().learned.insert(slug.clone());
            }
            Err(error) => {
                failed = true;
                let plural = &resource.info().plural;
                if lock().warned.insert(slug.clone()) {
                    tracing::warn!(
                        "Navis: could not read the indexes of `{plural}`, so its records are titled by their key; asking again in a few minutes: {error}"
                    );
                } else {
                    tracing::debug!("Navis: could not read the indexes of `{plural}`: {error}");
                }
            }
        }
    }
    if failed {
        lock().retry_at = now + RETRY_SECONDS;
    } else {
        titles.done.store(true, Ordering::Relaxed);
    }
}

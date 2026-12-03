//! Spike: can an admin work with any `#[model]` using only the framework's documented API?
//!
//! `Post::query()`, `Post::find()` and `post.delete()` are generated per model and aren't on the
//! `Model` trait (the generic ones are `#[doc(hidden)]` `__query`/`__delete`). So Navis's
//! `#[navis::resource]` macro, which sees the concrete model type, emits a small `Ops` impl that
//! calls the documented methods. Everything else is generic over `Ops`.

use std::future::Future;

use laravel::db::{self, Builder, Values};
use laravel::model::{CreateBuilder, Fill, Model};

/// What `#[navis::resource]` would generate for each resource (see `ops!` below).
pub trait Ops: 'static {
    type Model: Model;
    fn query() -> Builder<Self::Model>;
    fn find(key: <Self::Model as Model>::Key) -> impl Future<Output = laravel::Result<Option<Self::Model>>> + Send;
    fn delete(model: Self::Model) -> impl Future<Output = laravel::Result<()>> + Send;
}

/// Stands in for the proc macro: the three lines it would emit.
#[macro_export]
macro_rules! ops {
    ($resource:ident, $model:ty) => {
        impl $crate::Ops for $resource {
            type Model = $model;
            fn query() -> ::laravel::db::Builder<$model> {
                <$model>::query()
            }
            fn find(
                key: <$model as ::laravel::model::Model>::Key,
            ) -> impl ::std::future::Future<Output = ::laravel::Result<Option<$model>>> + Send {
                <$model>::find(key)
            }
            fn delete(model: $model) -> impl ::std::future::Future<Output = ::laravel::Result<()>> + Send {
                model.delete()
            }
        }
        ::inventory::submit! {
            $crate::ResourceEntry {
                name: stringify!($resource),
                table: || <$model as ::laravel::model::Model>::META.table,
                columns: || $crate::column_names::<$model>(),
            }
        }
    };
}

/// Q3: Navis keeps its own registry with `inventory`, as the framework does for its own kinds.
pub struct ResourceEntry {
    pub name: &'static str,
    pub table: fn() -> &'static str,
    pub columns: fn() -> Vec<&'static str>,
}
inventory::collect!(ResourceEntry);

pub fn resources() -> Vec<&'static ResourceEntry> {
    inventory::iter::<ResourceEntry>.into_iter().collect()
}

pub fn column_names<M: Model>() -> Vec<&'static str> {
    M::META.columns.iter().map(|field| field.name).collect()
}

/// Read: every row of any resource as text cells, through `META`.
pub async fn list<R: Ops>() -> laravel::Result<Vec<Vec<String>>> {
    let rows = R::query().get().await?;
    Ok(rows
        .iter()
        .map(|row| {
            R::Model::META
                .columns
                .iter()
                .map(|field| format!("{:?}", (field.value)(row)))
                .collect()
        })
        .collect())
}

/// Typed write: create any model from a validated input struct that fills it.
pub async fn create_from<M: Model>(input: impl Fill<M>) -> laravel::Result<M> {
    M::Create::from(CreateBuilder::<M>::new().fill(input)).await
}

/// Dynamic write: update a row by column name, as an auto-generated form does.
pub async fn update_by_name<M: Model>(key: i64, column: &str, value: String) -> laravel::Result<u64> {
    db::table(M::META.table)
        .filter(db::col(M::META.key.name()).eq(key))
        .update(Values::new().set(column, value))
        .await
}

/// Delete with the model's hooks and events: load it, then delete it.
pub async fn delete<R: Ops>(key: <R::Model as Model>::Key) -> laravel::Result<bool> {
    match R::find(key).await? {
        Some(model) => {
            R::delete(model).await?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Q1: column types for an empty create form, from the database at boot.
pub async fn column_types<M: Model>() -> laravel::Result<Vec<(String, String, bool)>> {
    let connection = db::connection(M::META.connection.unwrap_or("app"))?;
    let columns = connection.schema().columns(M::META.table).await?;
    Ok(columns.into_iter().map(|c| (c.name, c.type_name, c.nullable)).collect())
}

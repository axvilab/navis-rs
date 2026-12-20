//! What a table's rows are: named columns, each read as a value, and a key.

use laravel::model::{Field, Model};

use super::cell;

/// What a table's rows are: named columns, each read as a value, and a key. Every model is one,
/// through its metadata; a struct of the application's, the rows of a
/// [`TableData`](crate::TableData), derives it:
///
/// ```ignore
/// #[derive(Clone, Debug, navis::TableRow)]
/// pub struct Trace {
///     #[table_row(key)]
///     pub id: String,
///     pub status: i32,
/// }
/// ```
///
/// The derive also writes a typed handle for each field, as a model's `#[model]` does, which the
/// table's columns and filters take: `table.column(Trace::status)`.
pub trait TableRow: Clone + Send + Sync + 'static {
    /// The rows' name, which messages at start use: `Product`.
    const NAME: &'static str;

    /// Every column of a row, in order.
    fn columns() -> &'static [Field<Self>];

    /// The name of the column that holds the key.
    fn key_name() -> &'static str;

    /// The row's key as text, as an address or a form names the row: `12`.
    fn key(&self) -> String {
        Self::columns()
            .iter()
            .find(|field| field.name == Self::key_name())
            .and_then(|field| cell::read((field.value)(self)).1)
            .map(|key| key.plain())
            .unwrap_or_default()
    }
}

impl<M: Model> TableRow for M {
    const NAME: &'static str = M::META.name;

    fn columns() -> &'static [Field<Self>] {
        M::META.columns
    }

    fn key_name() -> &'static str {
        M::META.key.name()
    }
}

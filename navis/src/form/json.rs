//! Lists and maps a form sends into a JSON column.
//!
//! The input struct takes a list the way a form sends it, `Vec<String>` with its `each(..)` rules,
//! and the model keeps it in a JSON column, `Json<Vec<String>>`. The resource names such fields in
//! `json(..)`, and the panel writes each one through [`AsJson`].

use std::collections::{BTreeMap, HashMap};
use std::hash::BuildHasher;

use laravel::db::Json;

/// A list or map of an input struct, as the JSON column of the same name takes it.
#[doc(hidden)]
pub trait AsJson {
    type Column;
    fn into_json(self) -> Self::Column;
}

impl<T> AsJson for Vec<T> {
    type Column = Json<Self>;
    fn into_json(self) -> Self::Column {
        Json(self)
    }
}

impl<K, V> AsJson for BTreeMap<K, V> {
    type Column = Json<Self>;
    fn into_json(self) -> Self::Column {
        Json(self)
    }
}

impl<K, V, S: BuildHasher> AsJson for HashMap<K, V, S> {
    type Column = Json<Self>;
    fn into_json(self) -> Self::Column {
        Json(self)
    }
}

/// An optional list or map fills a column that may be empty.
impl<T: AsJson> AsJson for Option<T> {
    type Column = Option<T::Column>;
    fn into_json(self) -> Self::Column {
        self.map(AsJson::into_json)
    }
}

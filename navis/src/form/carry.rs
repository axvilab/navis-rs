//! A record's own values for the fields its user isn't allowed, as the form's input struct reads
//! them back: the struct gets the whole record, and an `Option` isn't written empty.

use std::fmt::Debug;

use laravel::db::Value as Db;
use serde_json::{Map, Value};

use super::*;
use crate::encrypted;

impl<M: Model + Debug> FormSpec<M> {
    /// What stands in the input struct of the form for a new record for the fields `withheld`:
    /// nothing for a list it can't do without; any other is left out.
    pub(crate) fn stand_ins(&self, withheld: &WithheldFields) -> Map<String, Value> {
        self.fields
            .iter()
            .filter(|spec| withheld.has(spec.field.name))
            .filter_map(|spec| Some((spec.field.name.to_owned(), empty_list(&spec.field)?)))
            .collect()
    }

    /// What stands in the input struct of the form for `record` for the fields `withheld`: the
    /// record's own values, and the names of those that are none of its columns. A `Sometimes` is
    /// left out, which keeps what the record has; a file is never sent back.
    pub(crate) fn carried(&self, record: &M, withheld: &WithheldFields) -> (Map<String, Value>, Vec<&'static str>) {
        let mut values = Map::new();
        let mut others = Vec::new();
        for spec in self.fields.iter().filter(|spec| withheld.has(spec.field.name)) {
            let field = &spec.field;
            let column = M::META.columns.iter().find(|column| column.name == field.name);
            let own = match column {
                _ if field.sometimes || self.create_only.contains(&field.name) => continue,
                Some(column) if !is_file(&field.kind) && field.kind != ValueShape::Password => {
                    let plain = encrypted::plain(record, column);
                    match plain {
                        // An encrypted value that isn't text is kept as its JSON.
                        Db::Text(Some(json)) if field.kind != ValueShape::Text && encrypted::holds(record, column) => {
                            serde_json::from_str(&json).ok()
                        }
                        plain => raw(plain),
                    }
                }
                Some(_) => None,
                None => {
                    others.push(field.name);
                    None
                }
            };
            if let Some(value) = own.or_else(|| empty_list(field)) {
                values.insert(field.name.to_owned(), value);
            }
        }
        (values, others)
    }

    /// The field whose `.allowed(..)` keeps `spec` from some users: its own, or one down the fields
    /// it offers what fits.
    fn ruled_by(&self, spec: &FieldSpec) -> Option<&'static str> {
        let mut at = spec;
        // The fields each comes after the one it waits for, so this ends.
        while at.rules.is_empty() {
            let other = at.depends.as_ref()?.other;
            at = self.fields.iter().find(|spec| spec.field.name == other)?;
        }
        Some(at.field.name)
    }

    /// Stops at start when a form that keeps a field from some users can't be saved without it:
    /// `resource` is the resource's name, `input` the name of the form's input struct and `fields`
    /// its fields.
    pub(crate) fn check_withheld(&self, editing: bool, (resource, input): (&str, &str), fields: &[Field]) {
        for spec in &self.fields {
            let Some(ruled) = self.ruled_by(spec) else { continue };
            let name = spec.field.name;
            let field = fields.iter().find(|field| field.name == name);
            let Some(field) = field.filter(|field| self.shows(spec, editing) && !field.may_be_left_out()) else {
                continue;
            };
            let column = M::META.columns.iter().any(|column| column.name == name);
            let kept = column && !is_file(&field.kind) && field.kind != ValueShape::Password;
            if empty_list(field).is_some() || (editing && kept) {
                continue;
            }
            let why = if editing {
                "and the record has no value to keep for it"
            } else {
                "and a new record is saved without it then"
            };
            let whose = if ruled == name {
                "`.allowed(..)`".to_owned()
            } else {
                format!("it offers what fits `{ruled}`, which is `.allowed(..)`")
            };
            panic!(
                "Navis: the form of `{resource}` keeps the field `{name}` from some users ({whose}), {why}, so `{input}::{name}` must be an `Option`/`Sometimes`"
            );
        }
    }
}

/// The value without the losses a form's text has: every digit of a number, every fraction of a
/// second. `None` for what JSON can't hold.
fn raw(value: Db<'_>) -> Option<Value> {
    fn or_null<T>(value: Option<T>, json: impl FnOnce(T) -> Value) -> Option<Value> {
        Some(value.map_or(Value::Null, json))
    }
    match value {
        Db::Boolean(value) => or_null(value, Value::from),
        Db::SmallInteger(value) => or_null(value, Value::from),
        Db::Integer(value) => or_null(value, Value::from),
        Db::BigInteger(value) => or_null(value, Value::from),
        Db::UnsignedInteger(value) => or_null(value, Value::from),
        Db::Real(value) => or_null(value, |value| Value::from(f64::from(value))),
        Db::Double(value) => or_null(value, Value::from),
        Db::Text(value) => or_null(value, |text| Value::from(text.into_owned())),
        Db::Binary(value) => or_null(value, |bytes| Value::from(bytes.into_owned())),
        Db::Date(value) => or_null(value, |value| Value::from(value.to_string())),
        Db::Time(value) => or_null(value, |value| Value::from(value.to_string())),
        Db::DateTime(value) => or_null(value, |value| Value::from(value.to_string())),
        Db::Timestamp(value) => or_null(value, |value| Value::from(value.to_string())),
        Db::Decimal(value) => or_null(value, |value| Value::from(value.to_string())),
        Db::Uuid(value) => or_null(value, |value| Value::from(value.to_string())),
        Db::Ulid(value) => or_null(value, |value| Value::from(value.to_string())),
        Db::Vector(value) => or_null(value, |value| Value::from(value.into_owned())),
        Db::Json(None) => Some(Value::Null),
        Db::Json(Some(json)) => serde_json::to_value(&json).ok(),
        _ => None,
    }
}

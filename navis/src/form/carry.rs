//! A record's own values, as its form's input struct reads them back: for the fields its user isn't
//! allowed, and for all the form would send when one cell of a table is changed. The struct gets the
//! whole record, and an `Option` isn't written empty.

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

    /// What the input struct of the form for `record` gets for the fields `asked`: the record's
    /// own values, and the names of the fields no column of it gives. A file is never sent back.
    pub(crate) fn carried(
        &self,
        record: &M,
        asked: impl Fn(&Field) -> bool,
    ) -> (Map<String, Value>, Vec<&'static str>) {
        let mut values = Map::new();
        let mut others = Vec::new();
        for spec in &self.fields {
            let field = &spec.field;
            if self.create_only.contains(&field.name) || !asked(field) {
                continue;
            }
            let own = match gives::<M>(field) {
                Gives::Column(column) => own_value(record, column, &field.kind),
                Gives::Parts(parts) => parts
                    .into_iter()
                    .map(|(name, column)| Some((name.to_owned(), raw((column.value)(record))?)))
                    .collect::<Option<Map<_, _>>>()
                    .map(Value::Object),
                Gives::Nothing => None,
                Gives::NoColumn => {
                    others.push(field.name);
                    None
                }
            };
            // A list the column keeps as NULL is an empty one to a field that can't do without it.
            let own = own.filter(|own| !own.is_null() || field.may_be_left_out());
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

    /// Whether the form for a record can be sent without anyone filling in `field`, one of its
    /// input struct's: the struct does without it, or the record gives it.
    pub(crate) fn fills_itself(field: &Field) -> bool {
        field.may_be_left_out()
            || empty_list(field).is_some()
            || matches!(gives::<M>(field), Gives::Column(_) | Gives::Parts(_))
    }

    /// Stops at start when a form that keeps a field from some users can't be saved without it:
    /// `resource` is the resource's name, `input` the name of the form's input struct and `fields`
    /// its fields.
    pub(crate) fn check_withheld(&self, editing: bool, (resource, input): (&str, &str), fields: &[Field]) {
        for spec in &self.fields {
            let Some(ruled) = self.ruled_by(spec) else { continue };
            let name = spec.field.name;
            let field = fields.iter().find(|field| field.name == name);
            let Some(field) = field.filter(|_| self.shows(spec, editing)) else {
                continue;
            };
            let alone = if editing {
                Self::fills_itself(field)
            } else {
                field.may_be_left_out() || empty_list(field).is_some()
            };
            if alone {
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

/// What of a record gives a field of its form.
enum Gives<M: 'static> {
    Column(&'static laravel::model::Field<M>),
    /// The columns of an embedded struct, each named after the field and its own.
    Parts(Vec<(&'static str, &'static laravel::model::Field<M>)>),
    /// Its column holds nothing a form sends back: a password's hash, where a file is.
    Nothing,
    NoColumn,
}

fn gives<M: Model>(field: &Field) -> Gives<M> {
    let column = |name: &str| M::META.columns.iter().find(|column| column.name == name);
    if let Some(column) = column(field.name) {
        if is_file(&field.kind) || field.kind == ValueShape::Password {
            return Gives::Nothing;
        }
        return Gives::Column(column);
    }
    let ValueShape::Group(parts) = &field.kind else {
        return Gives::NoColumn;
    };
    parts
        .iter()
        .map(|part| Some((part.name, column(&format!("{}_{}", field.name, part.name))?)))
        .collect::<Option<Vec<_>>>()
        .map_or(Gives::NoColumn, Gives::Parts)
}

/// The value `record` holds in `column`, an encrypted one in plain, for a field of `kind`.
fn own_value<M: Model + Debug>(record: &M, column: &laravel::model::Field<M>, kind: &ValueShape) -> Option<Value> {
    match encrypted::plain(record, column) {
        // An encrypted value that isn't text is kept as its JSON.
        Db::Text(Some(json)) if *kind != ValueShape::Text && encrypted::holds(record, column) => {
            serde_json::from_str(&json).ok()
        }
        plain => raw(plain),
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

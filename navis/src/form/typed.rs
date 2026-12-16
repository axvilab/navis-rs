//! A value the input struct holds, as the form sends it once a user put it in its boxes: what
//! [`testing`](crate::testing) fills a form with.

use std::fmt::Debug;

use serde_json::{Map, Value};

use super::rows::context;
use super::*;

/// What the boxes of the field `name` send for `value`, in their order: one box for most fields,
/// `tags[]` for each of several values, `lines[0][quantity]` for a list of rows, and
/// `specs[0][key]` with `specs[0][value]` for named values. Money goes in whole units and a moment
/// on the clock of `zone`, as the boxes show them.
pub(crate) fn typed<M: Model + Debug>(
    form: &FormSpec<M>,
    name: &str,
    value: &Value,
    names: &Names<'_>,
    zone: &TimeZone,
) -> Vec<(String, String)> {
    if let Some((_, row)) = form.row_fields().find(|(list, _)| *list == name) {
        return rows_of(name, value, |line| {
            let mut boxes = row.start(line, names, zone);
            let own = |field: &str| line.get(field).filter(|value| !value.is_null()).cloned();
            boxes.extend(own(row.key()).map(|key| (row.key().to_owned(), key)));
            for flag in row.flags() {
                boxes.extend(own(flag).map(|on| (flag.to_owned(), on)));
            }
            boxes
        });
    }
    match value {
        Value::Array(items) if items.iter().any(Value::is_object) => rows_of(name, value, Map::clone),
        Value::Array(items) => items.iter().map(|item| (format!("{name}[]"), text(item))).collect(),
        Value::Object(entries) => entries
            .iter()
            .enumerate()
            .flat_map(|(at, (key, value))| {
                [
                    (format!("{name}[{at}][key]"), key.clone()),
                    (format!("{name}[{at}][value]"), text(value)),
                ]
            })
            .collect(),
        _ => vec![(name.to_owned(), in_box(form, name, value, names, zone))],
    }
}

/// `value` in the one box of the field `name`.
fn in_box<M: Model>(form: &FormSpec<M>, name: &str, value: &Value, names: &Names<'_>, zone: &TimeZone) -> String {
    let Some(spec) = form.fields.iter().find(|spec| spec.field.name == name) else {
        return text(value);
    };
    // A password's box never starts with one, but the user types it as it is.
    if value.is_boolean() || spec.field.kind == ValueShape::Password {
        return text(value);
    }
    let Some(held) = start_scalar(value, &spec.field.kind) else {
        return String::new();
    };
    let formats = Formats::new(names.lang);
    match spec.fills() {
        Some(kind) => kind.fill(&held, &context(name, names, &formats, zone)),
        None => held.plain(),
    }
}

/// The boxes of each row of the list `name`, as `boxes` gives them for the row's values.
fn rows_of(
    name: &str,
    rows: &Value,
    boxes: impl Fn(&Map<String, Value>) -> Map<String, Value>,
) -> Vec<(String, String)> {
    let rows = rows.as_array().into_iter().flatten().filter_map(Value::as_object);
    rows.enumerate()
        .flat_map(|(at, row)| {
            let sent = |(field, value): (String, Value)| (format!("{name}[{at}][{field}]"), text(&value));
            boxes(row).into_iter().map(sent).collect::<Vec<_>>()
        })
        .collect()
}

/// A single value as a box sends it: a ticked one `1`, an empty one nothing.
fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(on) => if *on { "1" } else { "0" }.to_owned(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

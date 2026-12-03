//! Forms: creating and editing a record.
//!
//! A resource gets a form by naming the struct that fills its model:
//! `#[navis::resource(input = StoreProduct)]`, where `StoreProduct` is the application's own
//! `#[laravel::input(fills = Product)]`. The form has a field for each field of the struct, the
//! struct's validation decides what may be saved, and the model is written through the struct,
//! so nothing the struct doesn't name can be set.

#[doc(hidden)]
pub mod probe;

use laravel::model::Model;
use serde::Serialize;

use self::probe::{Field, FieldKind};
use crate::resource::words;
use crate::table::cell::{self, Kind, Scalar};
use crate::table::list::{Choice, Facts};

/// One field, as the form template draws it.
#[derive(Debug, Serialize)]
pub(crate) struct FieldView {
    pub name: &'static str,
    pub id: String,
    pub label: String,
    /// `text`, `number`, `date`, `password`, `checkbox` or `select`.
    pub control: &'static str,
    /// The record's value; empty for a new record and always for a password.
    pub value: String,
    pub required: bool,
    /// A number's step: `any` for fractions.
    pub step: Option<&'static str>,
    pub options: Vec<Choice>,
}

/// The fields of a form for `record`, or for a new record when there is none. Fields the form
/// can't draw yet (lists, nested structs) are left out.
pub(crate) fn view<M: Model>(fields: &[Field], record: Option<&M>, facts: Option<&Facts>) -> Vec<FieldView> {
    fields
        .iter()
        .filter(|field| !matches!(field.kind, FieldKind::List | FieldKind::Other))
        .map(|field| {
            // The column of the same name says what the model holds there.
            let column = M::META.columns.iter().find(|column| column.name == field.name);
            let read = record
                .zip(column)
                .map(|(record, column)| cell::read((column.value)(record)));
            let kind = read
                .as_ref()
                .map(|(kind, _)| *kind)
                .or_else(|| facts.and_then(|facts| facts.kind_of(field.name)));
            let control = control(field, kind);
            let value = match read.and_then(|(_, value)| value) {
                Some(_) if control == "password" => String::new(),
                Some(Scalar::Boolean(flag)) => if flag { "1" } else { "0" }.to_owned(),
                Some(value) => value.plain(),
                None => String::new(),
            };
            FieldView {
                name: field.name,
                id: format!("nv-field-{}", field.name),
                label: words(field.name),
                control,
                value,
                required: !field.optional && control != "checkbox",
                step: (field.kind == FieldKind::Number).then_some("any"),
                options: match &field.kind {
                    FieldKind::Choice(values) => values
                        .iter()
                        .map(|value| Choice {
                            value: (*value).to_owned(),
                            label: words(value),
                        })
                        .collect(),
                    _ => Vec::new(),
                },
            }
        })
        .collect()
}

/// The control a field is edited with.
fn control(field: &Field, column: Option<Kind>) -> &'static str {
    match &field.kind {
        FieldKind::Boolean => "checkbox",
        FieldKind::Integer | FieldKind::Number => "number",
        FieldKind::Choice(_) => "select",
        _ if field.name.ends_with("password") => "password",
        _ if column == Some(Kind::Date) => "date",
        _ => "text",
    }
}

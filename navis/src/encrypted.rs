//! Columns of the framework's `Encrypted`. The database value of such a column is its ciphertext,
//! which is nothing to show and nothing to save: written back, it would be encrypted once more
//! and lost to the application. So the forms of who may change the record show the plain value,
//! which a save encrypts again, and everything else shows only that there is one.

use std::fmt::Debug;

use laravel::db::Value;
use laravel::model::{Field, Model};

use crate::resource::StartValues;

/// What stands for an encrypted value outside a form.
pub(crate) const HIDDEN: &str = "••••••••";

/// How an `Encrypted` writes itself in debug output, which the framework documents.
const REDACTED: &str = "Encrypted([redacted])";

/// Whether `value`, which the field `field` of `record` holds, is the ciphertext of an `Encrypted`
/// or an `Option` of one.
///
/// The framework's metadata doesn't say what type a column is, and a text that decrypts may be
/// one the application encrypted itself, in a column of plain text, which stays as it is. The
/// model's debug output tells them apart: `#[model]` derives it, and an `Encrypted` writes
/// `Encrypted([redacted])` there, where text stands in quotes.
fn is_ciphertext<M: Debug>(record: &M, field: &str, value: &Value<'_>) -> bool {
    // The payload is JSON in base64, so most text is told by its start.
    if !matches!(value, Value::Text(Some(text)) if text.starts_with("eyJ")) {
        return false;
    }
    let debug = format!("{record:#?}");
    let name = format!("    {field}: ");
    // The field's own lines: its first, and those indented deeper.
    let mut lines = debug.lines().skip_while(|line| !line.starts_with(&name));
    let first = lines.next();
    first
        .into_iter()
        .chain(lines.take_while(|line| line.starts_with("     ")))
        .any(|line| line.trim_end_matches(',').ends_with(REDACTED))
}

/// Whether `column` of `record` holds an encrypted value.
pub(crate) fn holds<M: Debug>(record: &M, column: &Field<M>) -> bool {
    is_ciphertext(record, column.field, &(column.value)(record))
}

/// `value`, which the field `field` of `record` holds, as everything but a form shows it:
/// [`HIDDEN`] for an encrypted one.
pub(crate) fn shown<'a, M: Debug>(record: &M, field: &str, value: Value<'a>) -> Value<'a> {
    if is_ciphertext(record, field, &value) {
        Value::Text(Some(HIDDEN.into()))
    } else {
        value
    }
}

/// The value of `column`, as the form of who may change the record shows it: the plain text of an
/// encrypted one, or its JSON when it isn't text. The record was read, so its key is there.
pub(crate) fn plain<'a, M: Debug>(record: &'a M, column: &Field<M>) -> Value<'a> {
    match (column.value)(record) {
        Value::Text(Some(text)) if holds(record, column) => {
            Value::Text(laravel::crypt::decrypt_string(&text).ok().map(Into::into))
        }
        value => value,
    }
}

/// `value` for each column of `record` that holds an encrypted value, for a form to start from
/// in place of the record's own.
pub(crate) fn each<M: Model + Debug>(record: &M, value: &serde_json::Value) -> StartValues {
    M::META
        .columns
        .iter()
        .filter(|column| holds(record, column))
        .map(|column| (column.name.to_owned(), value.clone()))
        .collect()
}

/// The columns of `record` that hold an encrypted value, each with its plain text.
pub(crate) fn values<M: Model + Debug>(record: &M) -> Vec<(&'static str, String)> {
    M::META
        .columns
        .iter()
        .filter(|column| holds(record, column))
        .filter_map(|column| match plain(record, column) {
            Value::Text(Some(text)) => Some((column.name, text.into_owned())),
            _ => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::holds;
    use laravel::db::Value;
    use laravel::model::Field;

    /// Writes itself as the framework's `Encrypted` does.
    struct Encrypted;

    impl std::fmt::Debug for Encrypted {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("Encrypted([redacted])")
        }
    }

    #[derive(Debug)]
    #[allow(dead_code)]
    struct Auth {
        user: String,
        key: Encrypted,
    }

    #[derive(Debug)]
    #[allow(dead_code)]
    struct Record {
        note: String,
        token: Encrypted,
        next_token: Option<Encrypted>,
        auth: Auth,
        token_note: String,
    }

    #[test]
    fn a_column_is_told_by_its_type_and_not_by_its_text() {
        let record = Record {
            note: "\n    token_note: Encrypted([redacted])".to_owned(),
            token: Encrypted,
            next_token: Some(Encrypted),
            auth: Auth {
                user: "casey".to_owned(),
                key: Encrypted,
            },
            token_note: "Encrypted([redacted])".to_owned(),
        };
        let found = |field| {
            let column = Field::<Record> {
                name: field,
                field,
                value: |_| Value::Text(Some("eyJpdiI6".into())),
                required: true,
                relations: &[],
            };
            holds(&record, &column)
        };
        assert!(found("token"));
        assert!(found("next_token"));
        assert!(found("auth"), "a struct over several columns");
        assert!(!found("note"));
        assert!(!found("token_note"));
    }
}

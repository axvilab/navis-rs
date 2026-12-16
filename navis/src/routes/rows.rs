//! The rows of a has-many a form writes, between what was sent and what the input struct reads.

use super::*;
use crate::form::{FormRows, SHOWN};
use crate::resource::ReadRows;

/// Puts the rows the form sent into the request as its input struct reads them: each with what its
/// record has in everything the row didn't change. Called once the lists are tidied and all that
/// isn't the form's to send, `left_out`, is known.
pub(super) async fn read_rows(
    request: &mut Request,
    resource: &dyn AnyResource,
    form: FormSent<'_>,
    left_out: &[&'static str],
    reader: Reader<'_>,
) -> laravel::Result<ReadRows> {
    if resource.row_fields().is_empty() {
        return Ok(ReadRows::default());
    }
    let keys = match form {
        FormSent::Record(key) => (Some(key), None),
        FormSent::New { copy } => (None, copy),
        FormSent::Action => return Ok(ReadRows::default()),
    };
    let sent = sent_values(request).await?;
    let read = resource.read_rows(request, &sent, keys, left_out, reader).await?;
    put_rows(request, read.values.clone());
    Ok(read)
}

/// Puts `rows` in place of what the request has for each has-many.
pub(super) fn put_rows(request: &mut Request, rows: FormRows) {
    if rows.is_empty() {
        return;
    }
    request.transform_input(move |input| {
        for (field, rows) in &rows {
            match rows {
                Some(rows) => input.insert((*field).to_owned(), rows.clone()),
                None => input.remove(*field),
            };
        }
    });
}

impl ReadRows {
    /// What is wrong with the rows before the input struct reads them, with `refused`.
    pub(super) fn and_refused(&self, refused: Option<InvalidInput>) -> Option<InvalidInput> {
        if self.errors.is_empty() {
            return refused;
        }
        Some(form::with_kinds(refused, Some(self.errors.clone())))
    }

    /// Gives the form drawn again its rows as they were typed: in `sent`, what it is drawn from,
    /// and in the request, where `stays` says it answers the script; a request that goes back to
    /// its page through the session keeps only what the records don't hold.
    pub(super) fn put_back(&self, request: &mut Request, sent: &mut serde_json::Map<String, Value>, stays: bool) {
        for (field, rows) in &self.typed {
            match rows {
                Some(rows) => sent.insert((*field).to_owned(), rows.clone()),
                None => sent.remove(*field),
            };
        }
        put_rows(request, if stays { self.typed.clone() } else { self.kept.clone() });
    }

    /// The rows as a draft in the session keeps them: without secrets too.
    pub(super) fn draft(&self) -> FormRows {
        let mut kept = self.kept.clone();
        for (field, rows) in &mut kept {
            let secrets = self.secrets.iter().find(|(name, _)| name == field);
            let rows = rows.as_mut().and_then(Value::as_array_mut);
            let rows = rows.into_iter().flatten().filter_map(Value::as_object_mut);
            for row in rows {
                row.retain(|name, _| secrets.is_none_or(|(_, secrets)| !secrets.contains(&name.as_str())));
            }
        }
        kept
    }
}

/// The fields a form drawn again takes its rows from, besides its pickers.
pub(super) fn with_rows(resource: &dyn AnyResource, mut fields: Vec<&'static str>) -> Vec<&'static str> {
    let rows = resource.row_fields();
    if !rows.is_empty() {
        fields.extend(rows);
        fields.push(SHOWN);
    }
    fields
}

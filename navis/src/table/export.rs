//! A table as CSV, which [`Table::export_csv`](super::Table::export_csv) offers to download: the
//! rows as the table shows them, every page, written as they are sent.

use std::collections::HashMap;
use std::sync::Arc;

use laravel::http::Download;
use laravel::model::Model;
use laravel::stream::{self, BoxStream, StreamExt};

use super::cell::{self, Scalar};
use super::columns::Arranged;
use super::list::{Shape, ViewContext};
use super::{Read, Show, TitleLookup};
use crate::format::Formats;
use crate::i18n::Names;

/// How many rows are read from the database at a time.
pub(crate) const CHUNK: u64 = 500;

/// The byte order mark: Excel reads a CSV file as UTF-8 only with it, and other programs skip it.
const BOM: &str = "\u{feff}";

/// A column of the file: where its value comes from, and the decimals of the currency when it
/// holds money in the currency's smallest unit.
pub(crate) struct CsvColumn<M> {
    name: &'static str,
    read: Read<M>,
    minor_digits: Option<u32>,
    related: Option<Related>,
}

/// What a relation's column writes: the related records' titles, read for each chunk when the
/// user sees the related resource, else `hidden`, as for a record the user doesn't see.
pub(crate) struct Related {
    pub titles: Option<TitleLookup>,
    pub hidden: String,
}

/// The file's headings and columns: the columns the user shows, in their order, each headed as
/// the table heads it, a money column with its currency; `related` says what each relation's
/// column writes, by its name.
pub(crate) fn columns<M: Model>(
    shape: &Shape<'_, M>,
    mut related: HashMap<&'static str, Related>,
    cx: &ViewContext<'_>,
) -> (Vec<String>, Vec<CsvColumn<M>>) {
    let names = Names {
        i18n: cx.i18n,
        lang: cx.lang,
    };
    // A currency's decimals don't depend on the language.
    let formats = Formats::new("en");
    let arranged = Arranged::new(shape.table(), shape.columns(), cx.columns);
    let mut headings = Vec::new();
    let mut columns = Vec::new();
    for column in arranged.columns() {
        if arranged.hides(column) {
            continue;
        }
        let mut heading = names.field(column.name, column.label.as_deref());
        let mut minor_digits = None;
        if let Show::Money { currency, minor } = &column.show {
            heading = format!("{heading} ({})", currency.code());
            if *minor {
                minor_digits = Some(formats.currency_digits(currency.code()));
            }
        }
        headings.push(heading);
        columns.push(CsvColumn {
            name: column.name,
            read: column.read.clone(),
            minor_digits,
            related: related.remove(column.name),
        });
    }
    (headings, columns)
}

/// The download of `rows`, read a chunk at a time, under these headings.
pub(crate) fn download<M: Send + Sync + 'static>(
    name: String,
    headings: &[String],
    columns: Vec<CsvColumn<M>>,
    rows: BoxStream<'static, laravel::Result<Vec<M>>>,
) -> Download {
    let head = format!("{BOM}{}", line(headings.iter().map(|heading| field(heading))));
    let columns = Arc::new(columns);
    let body = rows.then(move |chunk| {
        let columns = Arc::clone(&columns);
        async move { chunk_text(&columns, &chunk?).await }
    });
    let file = stream::iter([Ok(head)]).chain(body);
    Download::try_stream(name, file).content_type("text/csv; charset=utf-8")
}

/// The lines of one chunk of rows; a relation's column reads the chunk's related records with
/// one query.
async fn chunk_text<M: Sync>(columns: &[CsvColumn<M>], rows: &[M]) -> laravel::Result<String> {
    let mut titles: HashMap<&'static str, HashMap<String, super::Titled>> = HashMap::new();
    for column in columns {
        if let Some(lookup) = column.related.as_ref().and_then(|related| related.titles.as_ref()) {
            let values = rows.iter().map(|row| column.read.value(row).into_owned()).collect();
            titles.insert(column.name, lookup(values).await?);
        }
    }
    Ok(rows
        .iter()
        .map(|row| {
            line(columns.iter().map(|column| {
                let (_, value) = cell::read(column.read.value(row));
                match &column.related {
                    None => value_text(value, column.minor_digits),
                    Some(related) => {
                        let Some(value) = value else {
                            return String::new();
                        };
                        match titles.get(column.name).and_then(|found| found.get(&value.plain())) {
                            Some(record) => value_text(Some(Scalar::Text(record.title.clone())), None),
                            None => field(&related.hidden),
                        }
                    }
                }
            }))
        })
        .collect())
}

/// One record of the file, ended as RFC 4180 ends them.
fn line(fields: impl Iterator<Item = String>) -> String {
    let mut out = fields.collect::<Vec<_>>().join(",");
    out.push_str("\r\n");
    out
}

/// A field as RFC 4180 writes it: in quotes, with its quotes doubled, when it holds a comma, a
/// quote, a line break, or spaces at its ends, which a reader would trim.
fn field(text: &str) -> String {
    let quoted = text.contains([',', '"', '\r', '\n']) || text.starts_with(' ') || text.ends_with(' ');
    if quoted {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// A value as the file writes it: raw, for a spreadsheet to compute with. Text that a
/// spreadsheet would run as a formula starts with `'`.
fn value_text(value: Option<Scalar>, minor_digits: Option<u32>) -> String {
    let text = match value {
        None => String::new(),
        Some(Scalar::Text(text)) => {
            if text.starts_with(['=', '+', '-', '@', '\t', '\r']) {
                format!("'{text}")
            } else {
                text
            }
        }
        Some(Scalar::Integer(amount)) if let Some(digits) = minor_digits => crate::form::in_whole_units(amount, digits),
        Some(Scalar::Json(json)) => json.to_string(),
        Some(other) => other.plain(),
    };
    field(&text)
}

#[cfg(test)]
mod tests {
    use super::{Scalar, field, line, value_text};

    #[test]
    fn fields_are_quoted_as_rfc_4180_says() {
        assert_eq!(field("plain"), "plain");
        assert_eq!(field("a, b"), "\"a, b\"");
        assert_eq!(field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(field("two\nlines"), "\"two\nlines\"");
        assert_eq!(field(" padded"), "\" padded\"");
        assert_eq!(line(["a".to_owned(), "b".to_owned()].into_iter()), "a,b\r\n");
    }

    #[test]
    fn values_are_raw_and_never_formulas() {
        assert_eq!(value_text(Some(Scalar::Integer(1999)), Some(2)), "19.99");
        assert_eq!(value_text(Some(Scalar::Integer(1999)), Some(0)), "1999");
        assert_eq!(value_text(Some(Scalar::Integer(-5)), None), "-5");
        assert_eq!(value_text(Some(Scalar::Number(2.5)), None), "2.5");
        assert_eq!(value_text(Some(Scalar::Boolean(true)), None), "true");
        assert_eq!(value_text(None, None), "");
        assert_eq!(value_text(Some(Scalar::Text("=1+1".into())), None), "'=1+1");
        assert_eq!(value_text(Some(Scalar::Text("-rope".into())), None), "'-rope");
        assert_eq!(
            value_text(Some(Scalar::Json(serde_json::json!(["a", "b"]))), None),
            "\"[\"\"a\"\",\"\"b\"\"]\""
        );
    }
}

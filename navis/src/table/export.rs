//! A table as CSV, which [`Table::export_csv`](super::Table::export_csv) offers to download: the
//! rows as the table shows them, every page, written as they are sent.

use std::collections::HashMap;
use std::sync::Arc;

use laravel::http::Download;

use laravel::stream::{self, BoxStream, StreamExt};

use super::cell::{self, CellValue};
use super::columns::Arranged;
use super::list::{Shape, ViewContext};
use super::{ManyCell, ManyReader, MorphColumn, Read, TableRow, TitleLookup};
use crate::format::Formats;

/// How many rows are read from the database at a time.
pub(crate) const CHUNK: u64 = 500;

/// The byte order mark: Excel reads a CSV file as UTF-8 only with it, and other programs skip it.
pub(crate) const BOM: &str = "\u{feff}";

/// A column of the file: where its value comes from, and the decimals of the currency when it
/// holds money in the currency's smallest unit.
pub(crate) struct CsvColumn<M> {
    read: Read<M>,
    /// The morph-to the column shows.
    morph: Option<MorphColumn<M>>,
    minor_digits: Option<u32>,
    related: Option<Related>,
}

/// What a relation's column writes: the related records' titles, or the values of their column
/// `show`, read for each chunk by the lookup `group` when the user sees the related resource,
/// else `hidden`, as for a record the user doesn't see.
pub(crate) struct Related {
    pub group: Option<usize>,
    pub show: Option<&'static str>,
    pub hidden: String,
    /// A to-many column: what reads its values from a row's JSON, and the name of the related
    /// model's key there; `None` while the user doesn't see the related resource.
    pub many: Option<Option<(ManyReader, &'static str)>>,
    /// A morph-to's column: for each model whose resource the user sees, its morph name, what the
    /// resource calls one of its records, and the lookup that reads them.
    pub kinds: Vec<(&'static str, String, usize)>,
}

/// The file's headings and columns: the columns the user shows, in their order, each headed as
/// the table heads it, a money column with its currency; `related` says what each relation's
/// column writes, by its name.
pub(crate) fn columns<M: TableRow>(
    shape: &Shape<'_, M>,
    mut related: HashMap<String, Related>,
    cx: &ViewContext<'_>,
) -> (Vec<String>, Vec<CsvColumn<M>>) {
    let names = cx.names();
    // A currency's decimals don't depend on the language.
    let formats = Formats::new("en");
    let arranged = Arranged::new(shape.table(), shape.columns(), cx.columns);
    let mut headings = Vec::new();
    let mut columns = Vec::new();
    for column in arranged.columns() {
        if arranged.hides(column) {
            continue;
        }
        let mut heading = names.field(&column.name, column.label.as_deref());
        let mut minor_digits = None;
        if let Some((currency, minor)) = column.money() {
            heading = format!("{heading} ({})", currency.code());
            if minor {
                minor_digits = Some(formats.currency_digits(currency.code()));
            }
        }
        headings.push(heading);
        columns.push(CsvColumn {
            read: column.read.clone(),
            morph: column.morph.clone(),
            minor_digits,
            related: related.remove(column.name.as_ref()),
        });
    }
    (headings, columns)
}

/// A row as JSON, which the columns of a relation to many records read their values from.
pub(crate) type AsJson<M> = fn(&M) -> serde_json::Value;

/// The download of `rows`, read a chunk at a time, under these headings; `lookups` read the
/// related records of the relations' columns, one for each related resource, and `json` gives a
/// row as JSON, which the columns of a relation to many records read their values from.
pub(crate) fn download<M: std::fmt::Debug + Send + Sync + 'static>(
    name: String,
    headings: &[String],
    (columns, json): (Vec<CsvColumn<M>>, AsJson<M>),
    lookups: Vec<TitleLookup>,
    rows: BoxStream<'static, laravel::Result<Vec<M>>>,
) -> Download {
    let head = format!("{BOM}{}", line(headings.iter().map(|heading| field(heading))));
    let columns = Arc::new(columns);
    let lookups = Arc::new(lookups);
    let body = rows.then(move |chunk| {
        let columns = Arc::clone(&columns);
        let lookups = Arc::clone(&lookups);
        async move { chunk_text((&columns, json), &lookups, &chunk?).await }
    });
    let file = stream::iter([Ok(head)]).chain(body);
    Download::try_stream(name, file).content_type("text/csv; charset=utf-8")
}

/// The lines of one chunk of rows; the relations' columns to one related resource read the
/// chunk's related records with one query.
async fn chunk_text<M: std::fmt::Debug + Sync>(
    (columns, json): (&[CsvColumn<M>], AsJson<M>),
    lookups: &[TitleLookup],
    rows: &[M],
) -> laravel::Result<String> {
    // The to-many columns' values, read from the rows' JSON.
    let readers: Vec<_> = columns
        .iter()
        .map(|column| {
            column
                .related
                .as_ref()
                .and_then(|related| related.many.clone().flatten())
        })
        .collect();
    let json: Vec<serde_json::Value> = if readers.iter().any(Option::is_some) {
        rows.iter().map(json).collect()
    } else {
        Vec::new()
    };
    let many: Vec<Option<Vec<ManyCell>>> = readers
        .iter()
        .map(|reader| {
            reader
                .as_ref()
                .map(|(reader, key)| json.iter().map(|row| reader.read(row, key)).collect())
        })
        .collect();
    let mut titles: Vec<HashMap<String, super::Titled>> = Vec::with_capacity(lookups.len());
    for (group, lookup) in lookups.iter().enumerate() {
        let mut values = Vec::new();
        for (column, cells) in columns.iter().zip(&many) {
            if let (Some(morph), Some(related)) = (&column.morph, &column.related) {
                let Some((kind, ..)) = related.kinds.iter().find(|(_, _, at)| *at == group) else {
                    continue;
                };
                let of_kind = rows.iter().filter(|row| morph.kind(row).as_deref() == Some(*kind));
                values.extend(of_kind.map(|row| column.read.value(row).into_owned()));
                continue;
            }
            if !column
                .related
                .as_ref()
                .is_some_and(|related| related.group == Some(group))
            {
                continue;
            }
            match cells {
                Some(cells) => {
                    for cell in cells {
                        if let ManyCell::Titles { keys, .. } = cell {
                            values.extend(keys.iter().map(ManyCell::value));
                        }
                    }
                }
                None => values.extend(rows.iter().map(|row| column.read.value(row).into_owned())),
            }
        }
        titles.push(lookup(values).await?);
    }
    Ok(rows
        .iter()
        .enumerate()
        .map(|(at, row)| {
            line(columns.iter().zip(&many).map(|(column, cells)| {
                let (_, value) = cell::read(column.read.value(row));
                let Some(related) = &column.related else {
                    return value_text(value, column.minor_digits);
                };
                if related.many.is_some() {
                    let found = related.group.and_then(|group| titles.get(group));
                    return match cells.as_ref().and_then(|cells| cells.get(at)) {
                        None => field(&related.hidden),
                        Some(ManyCell::Value(value)) => value_text(cell::read(value.clone()).1, column.minor_digits),
                        // Titles as a JSON list, which a spreadsheet keeps in one cell.
                        Some(ManyCell::Titles { keys, .. }) => {
                            let names: Vec<&str> = keys
                                .iter()
                                .filter_map(|key| found.and_then(|found| found.get(&ManyCell::plain(key))))
                                .map(|record| record.title.as_str())
                                .collect();
                            field(&serde_json::to_string(&names).unwrap_or_default())
                        }
                    };
                }
                let Some(value) = value else {
                    return String::new();
                };
                let kind = column.morph.as_ref().and_then(|morph| morph.kind(row));
                let kind = related.kinds.iter().find(|(name, ..)| kind.as_deref() == Some(*name));
                let found = related
                    .group
                    .or(kind.map(|(_, _, group)| *group))
                    .and_then(|group| titles.get(group))
                    .and_then(|found| found.get(&value.plain()));
                let Some(record) = found else {
                    return field(&related.hidden);
                };
                match related.show.and_then(|show| record.values.get(show)) {
                    Some(shown) => value_text(cell::read(shown.clone()).1, column.minor_digits),
                    None => {
                        let title = record.titled_as(kind.map(|(_, label, _)| label.as_str()));
                        value_text(Some(CellValue::Text(title)), None)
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

/// Whether a spreadsheet would run `text` as a formula.
fn runs(text: &str) -> bool {
    text.starts_with(['=', '+', '-', '@', '\t', '\r'])
}

/// A cell of a file someone sent, as it goes back to them: what a spreadsheet would run starts with
/// `'`, but a number below zero stays one.
pub(crate) fn never_a_formula(cell: &str) -> String {
    let number = |rest: &str| rest.starts_with(|c: char| c.is_ascii_digit());
    if runs(cell) && !cell.strip_prefix(['-', '+']).is_some_and(number) {
        format!("'{cell}")
    } else {
        cell.to_owned()
    }
}

/// A value as the file writes it: raw, for a spreadsheet to compute with. Text that a
/// spreadsheet would run as a formula starts with `'`.
fn value_text(value: Option<CellValue>, minor_digits: Option<u32>) -> String {
    let text = match value {
        None => String::new(),
        Some(CellValue::Text(text)) if runs(&text) => format!("'{text}"),
        Some(CellValue::Text(text)) => text,
        Some(CellValue::Integer(amount)) if let Some(digits) = minor_digits => {
            crate::form::in_whole_units(amount, digits)
        }
        Some(CellValue::Json(json)) => json.to_string(),
        Some(other) => other.plain(),
    };
    field(&text)
}

#[cfg(test)]
mod tests {
    use super::{CellValue, field, line, value_text};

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
        assert_eq!(value_text(Some(CellValue::Integer(1999)), Some(2)), "19.99");
        assert_eq!(value_text(Some(CellValue::Integer(1999)), Some(0)), "1999");
        assert_eq!(value_text(Some(CellValue::Integer(-5)), None), "-5");
        assert_eq!(value_text(Some(CellValue::Number(2.5)), None), "2.5");
        assert_eq!(value_text(Some(CellValue::Boolean(true)), None), "true");
        assert_eq!(value_text(None, None), "");
        assert_eq!(value_text(Some(CellValue::Text("=1+1".into())), None), "'=1+1");
        assert_eq!(value_text(Some(CellValue::Text("-rope".into())), None), "'-rope");
        assert_eq!(
            value_text(Some(CellValue::Json(serde_json::json!(["a", "b"]))), None),
            "\"[\"\"a\"\",\"\"b\"\"]\""
        );
    }
}

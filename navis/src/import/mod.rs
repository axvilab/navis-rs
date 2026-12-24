//! Importing a CSV file through a resource's form: the file waiting on the server, and which of its
//! columns goes to which field.

pub(crate) mod cell;
pub(crate) mod file;

use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::marker::PhantomData;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use laravel::model::Column;
use laravel::storage::{self, Disk};
use laravel::stream::StreamExt;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use self::cell::{DateOrder, Decimal, Guess};
use self::file::{Sheet, Unreadable};
use crate::form::{FieldView, SectionView};
use crate::i18n::Label;
use crate::relation::Owner;

/// How a table's records are imported from a CSV file, for
/// [`Table::import_csv`](crate::Table::import_csv).
///
/// ```ignore
/// // Each row is a new record.
/// table.import_csv(Import::new())
/// // A row whose SKU a product has changes it, and any other is a new product.
/// table.import_csv(Import::new().match_by(Product::sku))
/// // A supplier's price list: only the products there are.
/// table.import_csv(Import::new().match_by(Product::sku).update_only())
/// ```
#[must_use]
pub struct Import<M, S = Adding> {
    spec: ImportSpec,
    types: PhantomData<fn() -> (M, S)>,
}

/// The state of an [`Import`] whose rows are all new records.
#[derive(Debug)]
pub struct Adding;

/// The state of an [`Import`] after [`match_by`](Import::match_by).
#[derive(Debug)]
pub struct Matching;

impl<M, S> std::fmt::Debug for Import<M, S> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.spec.fmt(formatter)
    }
}

/// What an [`Import`] says, without its types.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ImportSpec {
    /// The column that tells which record a row is.
    pub by: Option<Owner>,
    /// Rows no record has are new ones.
    pub adds: bool,
}

impl<M> Import<M> {
    /// An import that adds new records, each row through the resource's form.
    pub const fn new() -> Self {
        Self {
            spec: ImportSpec { by: None, adds: true },
            types: PhantomData,
        }
    }

    /// A row whose value for `column` a record has already changes that record, as its form would
    /// with the file's columns typed anew: what the file has no column for stays. An empty cell
    /// empties the field. A row whose value no record has is a new one.
    ///
    /// Give it a column no two records share, such as a SKU: a value that several records have is
    /// said to be wrong. The column must be a field of the form.
    pub fn match_by<T>(self, column: Column<M, T>) -> Import<M, Matching>
    where
        T: serde::de::DeserializeOwned + Into<laravel::db::Value<'static>>,
    {
        Import {
            spec: ImportSpec {
                by: Some(Owner::of(column)),
                ..self.spec
            },
            types: PhantomData,
        }
    }
}

impl<M> Default for Import<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M> Import<M, Matching> {
    /// Only changes the records there are: a row that finds none is said to be wrong.
    pub const fn update_only(mut self) -> Self {
        self.spec.adds = false;
        self
    }
}

impl<M, S> Import<M, S> {
    pub(crate) const fn spec(&self) -> ImportSpec {
        self.spec
    }
}

/// The application's private disk: a file to import holds what isn't for everyone.
const DISK: &str = "local";
const DIRECTORY: &str = "navis-imports";
/// How long a file waits for its import.
const KEPT_FOR: Duration = Duration::from_secs(24 * 60 * 60);
const ID_LENGTH: usize = 32;
/// The largest file read back, in bytes: more than one that may be sent, for the list of what is wrong
/// with its rows. The disk's own limit is less than a file may have.
const LARGEST: u64 = 64 * 1024 * 1024;

/// A file that waits on the server, and what the user said of it so far.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Waiting {
    /// Who sent it: nobody else sees it.
    pub user: Value,
    /// The address of the resource it is for.
    pub resource: String,
    /// The name it was sent with.
    pub name: String,
    pub encoding: String,
    pub separator: char,
    /// Which column of the file, by its place, each field takes, by the field's name.
    pub columns: BTreeMap<String, usize>,
    /// How the file writes its numbers and dates, where the user said so and it wasn't told by them.
    #[serde(default)]
    pub decimal: Option<Decimal>,
    #[serde(default)]
    pub dates: Option<DateOrder>,
}

impl Waiting {
    /// The rows of the file, whose bytes are `bytes`.
    pub(crate) fn sheet(&self, bytes: &[u8]) -> Result<Sheet, Unreadable> {
        file::read(&file::decode(bytes, &self.encoding)?, self.separator)
    }

    /// What the values of `sheet` in the columns chosen say of how they are written.
    pub(crate) fn guess(&self, fields: &[FieldView], sheet: &Sheet) -> (Guess<Decimal>, Guess<DateOrder>) {
        let cells = |wanted: fn(&FieldView) -> bool| {
            let columns: Vec<(usize, bool)> = fields
                .iter()
                .filter(|field| wanted(field))
                .filter_map(|field| Some((*self.columns.get(field.name)?, is_whole(field))))
                .collect();
            sheet.rows.iter().flat_map(move |row| {
                let cells = columns.clone().into_iter();
                cells.filter_map(|(at, whole)| Some((row.cells.get(at)?.as_str(), whole)))
            })
        };
        let dates = cells(|field| matches!(field.control, "date" | "datetime-local"));
        (
            cell::guess_decimal(cells(is_number)),
            cell::guess_order(dates.map(|(cell, _)| cell)),
        )
    }
}

/// How far the check of a file's rows has come.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Checked {
    /// How many rows were looked at.
    pub done: usize,
    /// How many of the good ones change a record there is.
    #[serde(default)]
    pub changes: usize,
    pub wrong: Vec<WrongRow>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct WrongRow {
    /// Its place among the rows.
    pub at: usize,
    pub line: u64,
    /// The row's first value, for people to know it by.
    pub name: String,
    /// Each field's label and what is wrong with it.
    pub problems: Vec<(String, String)>,
}

/// How far the writing of a file's rows has come.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Written {
    /// How many rows are behind: saved, or not and said why.
    pub done: usize,
    /// The row at `done` was begun. Still so when the next request comes, the server stopped in the
    /// middle of it, and nobody knows whether it was saved.
    pub begun: bool,
    /// How many rows in a row the server itself failed on.
    pub failing: usize,
}

pub(crate) fn is_number(field: &FieldView) -> bool {
    field.control == "number" || field.decimal_keys
}

/// Whether the field takes numbers without a fraction only.
pub(crate) fn is_whole(field: &FieldView) -> bool {
    field.control == "number" && field.step.is_none()
}

fn path(id: &str, extension: &str) -> String {
    format!("{DIRECTORY}/{id}.{extension}")
}

/// Keeps a file that was sent, and gives it an id.
pub(crate) async fn keep(bytes: Vec<u8>, waiting: &Waiting) -> laravel::Result<String> {
    let disk = storage::disk(DISK)?;
    if let Err(error) = forget_old(&disk).await {
        tracing::warn!("Navis: old files of imports weren't deleted: {error}");
    }
    let id = laravel::str::random(ID_LENGTH);
    disk.put(&path(&id, "csv"), bytes).await?;
    save(&id, waiting).await?;
    Ok(id)
}

async fn put_json(id: &str, name: &str, value: &impl Serialize) -> laravel::Result<()> {
    storage::disk(DISK)?
        .put(&path(id, name), serde_json::to_string(value)?)
        .await
}

/// `None` when there is no such file yet.
async fn json_of<T: DeserializeOwned>(id: &str, name: &str) -> laravel::Result<Option<T>> {
    let disk = storage::disk(DISK)?;
    if disk.missing(&path(id, name)).await? {
        return Ok(None);
    }
    let bytes = disk.get_with_limit(&path(id, name), LARGEST).await?;
    Ok(Some(serde_json::from_slice(&bytes)?))
}

/// Keeps what was said of a file. Its rows are to be checked anew.
pub(crate) async fn save(id: &str, waiting: &Waiting) -> laravel::Result<()> {
    put_json(id, "json", waiting).await?;
    save_checked(id, &Checked::default()).await
}

/// How far the check of a file that [`find`] found has come.
pub(crate) async fn checked(id: &str) -> laravel::Result<Checked> {
    Ok(json_of(id, "check.json").await?.unwrap_or_default())
}

pub(crate) async fn save_checked(id: &str, checked: &Checked) -> laravel::Result<()> {
    put_json(id, "check.json", checked).await
}

/// How far the writing of a file that [`find`] found has come; `None` before it starts.
pub(crate) async fn written(id: &str) -> laravel::Result<Option<Written>> {
    json_of(id, "written.json").await
}

pub(crate) async fn save_written(id: &str, written: &Written) -> laravel::Result<()> {
    put_json(id, "written.json", written).await
}

/// The rows that weren't saved. Kept beside the count, which changes with each row.
pub(crate) async fn unsaved(id: &str) -> laravel::Result<Vec<WrongRow>> {
    Ok(json_of(id, "unsaved.json").await?.unwrap_or_default())
}

pub(crate) async fn save_unsaved(id: &str, unsaved: &[WrongRow]) -> laravel::Result<()> {
    put_json(id, "unsaved.json", &unsaved).await
}

/// Holds the import `id` for one request: two at once would write its rows twice.
pub(crate) struct Held(String);

fn held() -> &'static Mutex<HashSet<String>> {
    static HELD: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    HELD.get_or_init(Mutex::default)
}

impl Held {
    /// `None` while another request has it. The files are on this server's own disk, so it is the
    /// only one that writes from them.
    pub(crate) fn take(id: &str) -> Option<Self> {
        let mut held = held().lock().unwrap_or_else(PoisonError::into_inner);
        held.insert(id.to_owned()).then(|| Self(id.to_owned()))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        held().lock().unwrap_or_else(PoisonError::into_inner).remove(&self.0);
    }
}

/// The file with this id that `user` sent for `resource`, and its bytes.
pub(crate) async fn find(id: &str, user: &Value, resource: &str) -> laravel::Result<Option<(Waiting, Vec<u8>)>> {
    // It becomes a part of a path.
    if id.len() != ID_LENGTH || !id.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return Ok(None);
    }
    let Some(waiting) = json_of::<Waiting>(id, "json").await? else {
        return Ok(None);
    };
    if waiting.user != *user || waiting.resource != resource {
        return Ok(None);
    }
    let bytes = storage::disk(DISK)?.get_with_limit(&path(id, "csv"), LARGEST).await?;
    Ok(Some((waiting, bytes.to_vec())))
}

/// Deletes the files nobody came back to.
async fn forget_old(disk: &Disk) -> laravel::Result<()> {
    let mut files = disk.files(DIRECTORY);
    let mut old: Vec<String> = Vec::new();
    while let Some(file) = files.next().await {
        let file = file?;
        let modified = disk.last_modified(&file).await?;
        let age = modified.and_then(|at| SystemTime::now().duration_since(at).ok());
        if age.is_some_and(|age| age > KEPT_FOR) {
            old.push(file);
        }
    }
    for file in old {
        disk.delete(&file).await?;
    }
    Ok(())
}

/// The fields of a form that a file fills, and the labels of those it can't though the form can't do
/// without them: files, lists, rows.
pub(crate) fn fields(sections: Vec<SectionView>) -> (Vec<FieldView>, Vec<String>) {
    let mut fields = Vec::new();
    let mut missing = Vec::new();
    for field in sections.into_iter().flat_map(|section| section.fields) {
        if field.disabled {
            continue;
        }
        let one_value = !matches!(field.control, "file" | "files" | "choices" | "tags" | "pairs" | "rows");
        if one_value && field.kind.is_none() {
            fields.push(field);
        } else if field.required {
            missing.push(field.label);
        }
    }
    (fields, missing)
}

/// Finds each field its column, by the field's name or its label: in the user's language, or in
/// English as `english` has them, since a file often comes from another program.
pub(crate) fn match_columns(
    fields: &[FieldView],
    english: &[(Cow<'static, str>, Label)],
    sheet: &Sheet,
) -> BTreeMap<String, usize> {
    let headings: Vec<String> = sheet.headings.iter().map(|heading| plain(heading)).collect();
    let mut columns = BTreeMap::new();
    for field in fields {
        let mut names = vec![plain(&field.label), plain(field.name)];
        names.extend(
            english
                .iter()
                .filter(|(name, _)| *name == field.name)
                .map(|(_, label)| plain(&label.text)),
        );
        let found = headings.iter().enumerate().position(|(at, heading)| {
            !heading.is_empty() && names.contains(heading) && !columns.values().any(|taken| *taken == at)
        });
        if let Some(at) = found {
            columns.insert(field.name.to_owned(), at);
        }
    }
    columns
}

/// A heading as it is compared: its letters and digits, without what stands in brackets after it, as
/// an export writes `Price (USD)`.
fn plain(heading: &str) -> String {
    let heading = heading.split(" (").next().unwrap_or(heading);
    heading
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn headings_are_compared_by_their_letters() {
        assert_eq!(plain("Price (USD)"), "price");
        assert_eq!(plain("price_cents"), plain("Price cents"));
        assert_eq!(plain("  Дата випуску "), "датавипуску");
    }
}

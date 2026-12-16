//! Files a form uploads: where they are kept, and what happens to the one they replace.
//!
//! A file field is the input struct's own `UploadedFile`, with its rules:
//!
//! ```ignore
//! #[laravel::input(fills = Product)]
//! pub struct StoreProduct {
//!     #[fill(skip)]
//!     #[validate(image, max_kilobytes(2048))]
//!     pub photo: Option<UploadedFile>,
//! }
//! ```
//!
//! named in the resource's attribute, `#[navis::resource(input = StoreProduct, files(photo))]`.
//! The panel stores the file and writes where it went into the model's column of the same name,
//! an `Option<String>`. A new file replaces the old one, which is deleted once the record is saved.
//!
//! A field of several files, `photos: Vec<UploadedFile>`, fills a `Json<Vec<String>>` column: new
//! files join the ones kept, and each stored file can be removed on its own.

use std::marker::PhantomData;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use laravel::db::Json;
use laravel::http::UploadedFile;
use laravel::model::{Columns, Model};
use laravel::storage;

/// Where one file field keeps its files.
#[derive(Clone, Debug)]
pub(crate) struct Shelf {
    pub field: &'static str,
    pub disk: String,
    pub directory: String,
}

/// The file fields of one form, for one request.
#[doc(hidden)]
pub struct Uploads {
    shelves: Vec<Shelf>,
    /// The fields whose file the user asked to remove.
    removed: Vec<String>,
    /// The stored files the user asked to remove from a field of several.
    dropped: Vec<String>,
    /// The files stored during this request, as (field, path), to delete if the record isn't saved.
    stored: Mutex<Vec<(&'static str, String)>>,
    /// The files the record stops pointing at, as (field, path), to delete once it is saved.
    gone: Mutex<Vec<(String, String)>>,
    /// The file fields the form doesn't send, shown disabled or not at all: whatever comes for
    /// them changes nothing.
    unsent: Vec<&'static str>,
    /// The fields `.allowed(..)` keeps from the user, whose columns keep the record's values.
    withheld: Vec<&'static str>,
    /// The columns the save is of, when it isn't of a whole form: every other keeps its value.
    only: Vec<&'static str>,
}

/// The columns of a model that a save writes as its form says: all but those `.allowed(..)` keeps
/// from the user, or the one of the cell it is of.
#[doc(hidden)]
#[derive(Clone)]
pub struct Written(Vec<&'static str>);

impl Written {
    /// The columns `names`.
    pub(crate) const fn of(names: Vec<&'static str>) -> Self {
        Self(names)
    }
}

impl<M> Columns<M> for Written {
    fn names(self) -> Vec<&'static str> {
        self.0
    }
}

impl Uploads {
    pub(crate) fn new(shelves: Vec<Shelf>, removed: Vec<String>, dropped: Vec<String>) -> Self {
        Self {
            shelves,
            removed,
            dropped,
            stored: Mutex::default(),
            gone: Mutex::default(),
            unsent: Vec::new(),
            withheld: Vec::new(),
            only: Vec::new(),
        }
    }

    /// The same, for a form that doesn't send the fields `unsent`: files sent for them anyway
    /// aren't stored, and their files stay as they are.
    pub(crate) fn without(mut self, unsent: Vec<&'static str>) -> Self {
        self.unsent = unsent;
        self
    }

    /// The same, for a user the fields `withheld` are kept from.
    pub(crate) fn withholding(mut self, withheld: &[&'static str]) -> Self {
        self.withheld = withheld.to_vec();
        self
    }

    /// The same, for a save of the columns `only` alone, when there are any, such as a cell's.
    pub(crate) fn of_only(mut self, only: &[&'static str]) -> Self {
        self.only = only.to_vec();
        self
    }

    /// When the save doesn't write every column of `M`, those it does: what it leaves out as it
    /// gives the others the record's values again, whatever the input struct made of them.
    #[must_use]
    pub fn written<M: Model>(&self) -> Option<Written> {
        if !self.only.is_empty() {
            return Some(Written(self.only.clone()));
        }
        if self.withheld.is_empty() {
            return None;
        }
        let names = M::META.columns.iter().map(|column| column.name);
        Some(Written(names.filter(|name| !self.withheld.contains(name)).collect()))
    }

    /// Whether the form doesn't send the field.
    fn unsent(&self, field: &str) -> bool {
        self.unsent.contains(&field)
    }

    /// Whether the field keeps the stored file at `path`: the user didn't remove it.
    fn keeps(&self, field: &str, path: &str) -> bool {
        !self.removed(field) && !self.dropped.iter().any(|dropped| dropped == path)
    }

    fn shelf(&self, field: &str) -> laravel::Result<&Shelf> {
        self.shelves
            .iter()
            .find(|shelf| shelf.field == field)
            .ok_or_else(|| laravel::Error::msg(format!("Navis: `{field}` isn't a file field of this form")))
    }

    /// Keeps `file` in the field's directory under a name people can read, and returns where
    /// it went. See [`stored_name`].
    pub async fn store(&self, field: &str, file: &UploadedFile) -> laravel::Result<String> {
        let shelf = self.shelf(field)?;
        let name = stored_name(file.client_name(), file.extension(), &laravel::str::random(6));
        let path = file
            .store_as(shelf.directory.as_str(), name)
            .disk(shelf.disk.as_str())
            .await?;
        self.stored
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((shelf.field, path.clone()));
        Ok(path)
    }

    /// Deletes the files stored during this request: the record they were for wasn't saved.
    pub async fn undo(&self) {
        let stored = std::mem::take(&mut *self.stored.lock().unwrap_or_else(PoisonError::into_inner));
        for (field, path) in stored {
            self.forget(field, &path).await;
        }
    }

    /// Notes a file the record stops pointing at, to delete with [`forget_gone`](Self::forget_gone)
    /// once the save, links and all, is done: a save taken back still points at it.
    pub fn forget_later(&self, field: &str, path: &str) {
        self.gone
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((field.to_owned(), path.to_owned()));
    }

    /// Deletes the files noted by [`forget_later`](Self::forget_later): the record is saved.
    pub async fn forget_gone(&self) {
        let gone = std::mem::take(&mut *self.gone.lock().unwrap_or_else(PoisonError::into_inner));
        for (field, path) in gone {
            self.forget(&field, &path).await;
        }
    }

    /// Whether the user asked to remove the field's file.
    #[must_use]
    pub fn removed(&self, field: &str) -> bool {
        self.removed.iter().any(|removed| removed == field)
    }

    /// Deletes a file the record no longer points at. A file that can't be deleted is only
    /// reported: the record is already saved.
    pub async fn forget(&self, field: &str, path: &str) {
        let deleted = match self.shelf(field) {
            Ok(shelf) => match storage::disk(&shelf.disk) {
                Ok(disk) => disk.delete(path).await,
                Err(error) => Err(error),
            },
            Err(error) => Err(error),
        };
        if let Err(error) = deleted {
            tracing::warn!(field, path, %error, "Navis: a file the record no longer points at was not deleted");
        }
    }
}

/// The extensions a file keeps when its bytes show it is one of these: pictures, sound, video,
/// documents and archives, which a browser opening them never runs. Anything else the bytes show,
/// such as HTML, XML, a program or Flash, is kept as `.bin`.
const DETECTED: &[&str] = &[
    "jpg", "png", "gif", "webp", "avif", "bmp", "ico", "tif", "heif", "jxl", "jp2", "mp4", "m4v", "mkv", "webm", "mov",
    "avi", "wmv", "mpg", "mp3", "m4a", "opus", "ogg", "flac", "wav", "aac", "aiff", "midi", "amr", "pdf", "doc",
    "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "rtf", "epub", "zip", "tar", "rar", "gz", "bz2", "7z",
    "xz", "zst",
];

/// The extensions a file whose bytes show nothing may keep from the name it was sent with: plain
/// text, which a browser shows as text. Never `html`, `svg`, `xml`, `js` or anything else a
/// browser would run on the panel's own origin.
const PLAIN: &[&str] = &["txt", "csv", "tsv", "md", "log", "json"];

/// What a file is kept as when nothing safer can be said about it: a download, never a page.
const OPAQUE: &str = "bin";

/// The name a file is kept under: the name it was sent with, made safe (`Storm lantern (1).PNG`
/// is `storm-lantern-1`), a random part so two files never share a name, and an extension that
/// can't make the file run in a browser: the one its contents show when that is a picture, sound,
/// video, document or archive; else the one it was sent with when that is plain text; else
/// `bin`. So an HTML, SVG or script file sent under any name is kept as a download.
pub(crate) fn stored_name(sent: &str, detected: Option<&str>, random: &str) -> String {
    use laravel::str::Str;

    // Only the name, never a path someone put in front of it.
    let sent = sent.rsplit(['/', '\\']).next().unwrap_or(sent);
    let (stem, sent_extension) = sent.rsplit_once('.').unwrap_or((sent, ""));
    let words = stem.replace(['.', '_'], " ");
    let mut stem: String = words.ascii().slug().chars().take(40).collect();
    stem = stem.trim_matches('-').to_owned();
    if stem.is_empty() {
        stem = "file".to_owned();
    }
    let random = random.to_lowercase();
    let extension = match detected {
        Some(detected) if DETECTED.contains(&detected) => detected.to_owned(),
        Some(_) => OPAQUE.to_owned(),
        None => {
            let sent = sent_extension.to_lowercase();
            if PLAIN.contains(&sent.as_str()) {
                sent
            } else {
                OPAQUE.to_owned()
            }
        }
    };
    format!("{stem}-{random}.{extension}")
}

/// A file field of an input struct: one file, an optional one, or several.
#[doc(hidden)]
pub trait UploadField {
    /// What the model's column is written with: where the file went, or a list of those.
    type Column;
    /// A new file takes the old one's place, rather than joining the others.
    const ONE: bool;
    /// The files sent, taken out of the struct so the rest of it can fill the model.
    fn take_uploads(&mut self) -> Vec<UploadedFile>;
    /// The column's value for the files it holds now, in order.
    fn column(paths: Vec<String>) -> Self::Column;
}

impl UploadField for Option<UploadedFile> {
    type Column = Option<String>;
    const ONE: bool = true;
    fn take_uploads(&mut self) -> Vec<UploadedFile> {
        self.take().into_iter().collect()
    }
    fn column(paths: Vec<String>) -> Self::Column {
        paths.into_iter().next()
    }
}

impl UploadField for UploadedFile {
    type Column = String;
    const ONE: bool = true;
    fn take_uploads(&mut self) -> Vec<UploadedFile> {
        vec![self.clone()]
    }
    fn column(paths: Vec<String>) -> Self::Column {
        paths.into_iter().next().unwrap_or_default()
    }
}

impl UploadField for Vec<UploadedFile> {
    type Column = Json<Vec<String>>;
    const ONE: bool = false;
    fn take_uploads(&mut self) -> Vec<UploadedFile> {
        std::mem::take(self)
    }
    fn column(paths: Vec<String>) -> Self::Column {
        Json(paths)
    }
}

impl UploadField for Option<Vec<UploadedFile>> {
    type Column = Option<Json<Vec<String>>>;
    const ONE: bool = false;
    fn take_uploads(&mut self) -> Vec<UploadedFile> {
        self.take().unwrap_or_default()
    }
    fn column(paths: Vec<String>) -> Self::Column {
        Some(Json(paths))
    }
}

/// The files of one field, taken out of the input struct before it fills the model.
#[doc(hidden)]
pub struct Taken<F> {
    files: Vec<UploadedFile>,
    field: PhantomData<fn() -> F>,
}

impl<F: UploadField> Taken<F> {
    pub fn of(field: &mut F) -> Self {
        Self {
            files: field.take_uploads(),
            field: PhantomData,
        }
    }

    /// Of the files the record points at now, the ones it keeps: none when a new file takes the
    /// only one's place, else those the user didn't remove.
    fn kept(&self, uploads: &Uploads, name: &str, old: &[String]) -> Vec<String> {
        if uploads.unsent(name) {
            return old.to_vec();
        }
        if F::ONE && !self.files.is_empty() {
            return Vec::new();
        }
        old.iter().filter(|path| uploads.keeps(name, path)).cloned().collect()
    }

    /// Stores the new files and returns what the column is written with: the files kept, then
    /// the new ones. `None` when nothing changed.
    pub async fn write(&self, uploads: &Uploads, name: &str, old: &[String]) -> laravel::Result<Option<F::Column>> {
        let mut paths = self.kept(uploads, name, old);
        if uploads.unsent(name) || (self.files.is_empty() && paths.len() == old.len()) {
            return Ok(None);
        }
        for file in &self.files {
            paths.push(uploads.store(name, file).await?);
        }
        Ok(Some(F::column(paths)))
    }

    /// The files the record stops pointing at, to delete once it is saved.
    pub fn gone(&self, uploads: &Uploads, name: &str, old: &[String]) -> Vec<String> {
        let kept = self.kept(uploads, name, old);
        old.iter().filter(|path| !kept.contains(path)).cloned().collect()
    }
}

/// A model column that holds where files were stored.
#[doc(hidden)]
pub trait StoredPaths {
    fn stored_paths(&self) -> Vec<String>;
}

impl StoredPaths for String {
    fn stored_paths(&self) -> Vec<String> {
        if self.is_empty() {
            Vec::new()
        } else {
            vec![self.clone()]
        }
    }
}

impl StoredPaths for Option<String> {
    fn stored_paths(&self) -> Vec<String> {
        self.as_ref().map(StoredPaths::stored_paths).unwrap_or_default()
    }
}

impl StoredPaths for Json<Vec<String>> {
    fn stored_paths(&self) -> Vec<String> {
        self.0.iter().filter(|path| !path.is_empty()).cloned().collect()
    }
}

impl StoredPaths for Option<Json<Vec<String>>> {
    fn stored_paths(&self) -> Vec<String> {
        self.as_ref().map(StoredPaths::stored_paths).unwrap_or_default()
    }
}

/// A stored file as a form shows it.
#[derive(Debug, serde::Serialize)]
pub(crate) struct FileView {
    /// Where it is stored, which a field of several files sends back to remove it.
    pub path: String,
    /// The stored file's name, such as `3f9c….png`.
    pub name: String,
    /// Where it can be opened, when its disk serves files.
    pub url: Option<String>,
    /// Its extension in capitals, such as `PDF`, for the badge of a file that isn't a picture.
    pub extension: String,
    /// Whether the browser can show it as a picture.
    pub image: bool,
}

impl FileView {
    pub(crate) async fn of(path: &str, disk: &str) -> Self {
        let name = path.rsplit('/').next().unwrap_or(path).to_owned();
        let extension = name
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_lowercase())
            .unwrap_or_default();
        let url = match storage::disk(disk) {
            Ok(disk) => disk.url(path).await.ok(),
            Err(_) => None,
        };
        let image = matches!(extension.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif");
        Self {
            path: path.to_owned(),
            name,
            url,
            extension: extension.to_uppercase(),
            image,
        }
    }
}

/// How long the signed address of a picture on a private disk works: longer than a page stays
/// open with pictures still to load.
const SIGNED: Duration = Duration::from_secs(60 * 60);

/// Where the browser loads the stored picture `path` from: its address on `disk`, signed for an
/// hour when the disk is private, or `path` itself when it is a web address. Any other scheme,
/// such as `javascript:` or `data:`, is no picture.
pub(crate) async fn picture_address(path: &str, disk: &str) -> Option<String> {
    let path = path.trim();
    if let Some((scheme, _)) = path.split_once(':')
        && !scheme.contains('/')
    {
        let web = ["http", "https"].iter().any(|known| scheme.eq_ignore_ascii_case(known));
        return web.then(|| path.to_owned());
    }
    let disk = match storage::disk(disk) {
        Ok(disk) => disk,
        Err(error) => {
            tracing::warn!(path, %error, "Navis: a picture's disk can't be used");
            return None;
        }
    };
    match disk.url(path).await {
        Ok(url) => Some(url),
        Err(_) => disk.temporary_url(path, SIGNED).await.ok(),
    }
}

#[cfg(test)]
mod tests {
    use super::stored_name;

    #[test]
    fn stored_names_are_readable_and_safe() {
        assert_eq!(
            stored_name("Storm lantern (1).PNG", Some("png"), "K3f9X2"),
            "storm-lantern-1-k3f9x2.png"
        );
        assert_eq!(stored_name("../../etc/passwd", None, "abc123"), "passwd-abc123.bin");
        assert_eq!(
            stored_name("C:\\photos\\boat.webp", Some("webp"), "abc123"),
            "boat-abc123.webp"
        );
        assert_eq!(stored_name("Якір.jpg", Some("jpg"), "abc123"), "iakir-abc123.jpg");
        assert_eq!(stored_name(".png", Some("png"), "abc123"), "file-abc123.png");
        assert_eq!(stored_name("notes.tar.gz", Some("gz"), "abc123"), "notes-tar-abc123.gz");
        assert_eq!(stored_name("evil.ph p", None, "abc123"), "evil-abc123.bin");
        assert_eq!(stored_name("Price list.CSV", None, "abc123"), "price-list-abc123.csv");
    }

    #[test]
    fn what_a_browser_would_run_is_kept_as_a_download() {
        // Bytes that show nothing keep no active extension from their name.
        for name in [
            "page.html",
            "page.htm",
            "page.xhtml",
            "logo.svg",
            "feed.xml",
            "app.js",
            "app.mjs",
            "x.php",
        ] {
            let stored = stored_name(name, None, "abc123");
            assert!(stored.ends_with(".bin"), "{name} is kept as {stored}");
        }
        // Bytes that show HTML, XML, a script or a program are a download, whatever the name.
        for detected in ["html", "xml", "sh", "swf", "exe", "elf", "wasm"] {
            assert_eq!(stored_name("photo.png", Some(detected), "abc123"), "photo-abc123.bin");
        }
        // A picture sent under an active name keeps the picture's extension.
        assert_eq!(stored_name("logo.svg", Some("png"), "abc123"), "logo-abc123.png");
    }
}

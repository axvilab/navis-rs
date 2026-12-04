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

use std::sync::{Mutex, PoisonError};

use laravel::http::UploadedFile;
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
    /// The files stored during this request, as (field, path), to delete if the record isn't saved.
    stored: Mutex<Vec<(&'static str, String)>>,
}

impl Uploads {
    pub(crate) fn new(shelves: Vec<Shelf>, removed: Vec<String>) -> Self {
        Self {
            shelves,
            removed,
            stored: Mutex::default(),
        }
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

/// The name a file is kept under: the name it was sent with, made safe (`Storm lantern (1).PNG`
/// is `storm-lantern-1`), a random part so two files never share a name, and the extension its
/// contents show, else the one it was sent with if that is plain letters and digits.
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
    let extension = detected.map(str::to_owned).or_else(|| {
        let extension = sent_extension.to_lowercase();
        let plain =
            !extension.is_empty() && extension.len() <= 8 && extension.chars().all(|c| c.is_ascii_alphanumeric());
        plain.then_some(extension)
    });
    match extension {
        Some(extension) => format!("{stem}-{random}.{extension}"),
        None => format!("{stem}-{random}"),
    }
}

/// A file field of an input struct: an optional file, or one the form requires.
#[doc(hidden)]
pub trait UploadField {
    /// The file sent, taken out of the struct so the rest of it can fill the model.
    fn take_upload(&mut self) -> Option<UploadedFile>;
}

impl UploadField for Option<UploadedFile> {
    fn take_upload(&mut self) -> Option<UploadedFile> {
        self.take()
    }
}

impl UploadField for UploadedFile {
    fn take_upload(&mut self) -> Option<UploadedFile> {
        Some(self.clone())
    }
}

/// A model column that holds where a file was stored.
#[doc(hidden)]
pub trait StoredPath {
    fn stored_path(&self) -> Option<String>;
}

impl StoredPath for String {
    fn stored_path(&self) -> Option<String> {
        (!self.is_empty()).then(|| self.clone())
    }
}

impl StoredPath for Option<String> {
    fn stored_path(&self) -> Option<String> {
        self.as_ref().and_then(StoredPath::stored_path)
    }
}

/// A stored file as a form shows it.
#[derive(Debug, serde::Serialize)]
pub(crate) struct FileView {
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
            name,
            url,
            extension: extension.to_uppercase(),
            image,
        }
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
        assert_eq!(stored_name("../../etc/passwd", None, "abc123"), "passwd-abc123");
        assert_eq!(
            stored_name("C:\\photos\\boat.webp", Some("webp"), "abc123"),
            "boat-abc123.webp"
        );
        assert_eq!(stored_name("Якір.jpg", Some("jpg"), "abc123"), "iakir-abc123.jpg");
        assert_eq!(stored_name(".png", Some("png"), "abc123"), "file-abc123.png");
        assert_eq!(stored_name("notes.tar.gz", None, "abc123"), "notes-tar-abc123.gz");
        assert_eq!(stored_name("evil.ph p", None, "abc123"), "evil-abc123");
    }
}

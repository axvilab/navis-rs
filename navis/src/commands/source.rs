//! Where a command writes its one file or crate, and the lines that bring a file into the
//! application.
//! Nothing here changes a file that exists.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Component, Path, PathBuf};

use super::names;

/// The folder of the panel's files unless `--path` says another.
const FOLDER: &str = "src/admin";

/// The folder of the application's own crates unless `--path` says another.
const PACKAGES: &str = "packages";

/// A file to write, under the application's `src`.
#[derive(Debug)]
pub(super) struct Source {
    /// The application's own folder.
    base: PathBuf,
    /// The file, from there: `src/admin/posts.rs`.
    file: PathBuf,
}

impl Source {
    /// The file of `module` in `--path`'s folder, or the file `--path` names itself, in the
    /// application at `base`.
    pub fn new(base: &Path, path: Option<&Path>, module: &str) -> Result<Self, String> {
        check_base(base)?;
        let path = path.unwrap_or(Path::new(FOLDER));
        let outside = || {
            format!(
                "`--path {}` isn't under `src`: give a folder of the application's code, such as `--path {FOLDER}`",
                path.display()
            )
        };
        let mut file = inside(base, path)
            .filter(|file| file.starts_with("src"))
            .ok_or_else(outside)?;
        if file.extension().is_none_or(|extension| extension != "rs") {
            file.push(format!("{module}.rs"));
        }
        let source = Self {
            base: base.to_owned(),
            file,
        };
        for module in source.modules() {
            if !names::is_snake(&module) || names::is_keyword(&module) {
                return Err(format!(
                    "`{module}` in `{}` can't be a module: lower-case letters, digits and `_`, and no word of Rust",
                    source.shown()
                ));
            }
        }
        Ok(source)
    }

    /// The modules from the application's root to the file: `admin`, `posts`.
    fn modules(&self) -> Vec<String> {
        self.file
            .with_extension("")
            .components()
            .skip(1)
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect()
    }

    /// The file as the commands name it, from the application's folder.
    pub fn shown(&self) -> String {
        self.file.display().to_string()
    }

    /// Writes the file, and its folder when there is none. A file or a module that exists stays
    /// as it is.
    pub fn write(&self, contents: &str) -> Result<(), String> {
        let taken = |file: &Path| {
            format!(
                "`{}` already exists, and nothing was written: give another `--path`, or delete it first",
                file.display()
            )
        };
        let folder = self.file.with_extension("").join("mod.rs");
        if self.base.join(&folder).exists() {
            return Err(taken(&folder));
        }
        let file = self.base.join(&self.file);
        let written = file
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| OpenOptions::new().write(true).create_new(true).open(&file))
            .and_then(|mut file| file.write_all(contents.as_bytes()));
        written.map_err(|error| match error.kind() {
            ErrorKind::AlreadyExists => taken(&self.file),
            _ => format!("`{}` couldn't be written: {error}", self.shown()),
        })
    }

    /// The `mod` lines the file needs, each with the file it goes in: the nearest module that
    /// exists, and before it those still to be made. The crate's own file comes last.
    pub fn lines(&self) -> Vec<(String, String)> {
        let mut lines = Vec::new();
        let mut module = self.file.with_extension("");
        while let Some(parent) = module.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            let name = module.file_name().unwrap_or_default().to_string_lossy();
            let (file, exists) = self.file_of(parent);
            lines.push((file.display().to_string(), format!("pub mod {name};")));
            if exists {
                break;
            }
            module = parent.to_owned();
        }
        lines
    }

    /// The file that declares the modules of `folder`, and whether it is there: `src/admin.rs` or
    /// `src/admin/mod.rs`, and for `src` the crate's root.
    fn file_of(&self, folder: &Path) -> (PathBuf, bool) {
        let files = if folder == Path::new("src") {
            [folder.join("lib.rs"), folder.join("main.rs")]
        } else {
            [folder.join("mod.rs"), folder.with_extension("rs")]
        };
        match files.iter().find(|file| self.base.join(file).exists()) {
            Some(file) => (file.clone(), true),
            None => {
                let [first, _] = files;
                (first, false)
            }
        }
    }
}

/// A crate to write, in the application's folder.
pub(super) struct Package {
    /// The application's own folder.
    base: PathBuf,
    /// The crate's, from there: `packages/navis-activity-log`.
    folder: PathBuf,
}

impl Package {
    /// The crate called `name` in `--path`'s folder, in the application at `base`.
    pub fn new(base: &Path, path: Option<&Path>, name: &str) -> Result<Self, String> {
        check_base(base)?;
        let path = path.unwrap_or(Path::new(PACKAGES));
        let folder = inside(base, path).ok_or_else(|| {
            format!(
                "`--path {}` isn't in the application's folder: give one that is, such as `--path {PACKAGES}`",
                path.display()
            )
        })?;
        Ok(Self {
            base: base.to_owned(),
            folder: folder.join(name),
        })
    }

    /// The folder as the command names it, from the application's.
    pub fn shown(&self) -> String {
        self.folder.display().to_string()
    }

    /// Writes the crate. A folder that exists stays as it is.
    pub fn write(&self, manifest: &str, code: &str) -> Result<(), String> {
        let folder = self.base.join(&self.folder);
        if folder.exists() {
            return Err(format!(
                "`{}` already exists, and nothing was written: give another `--path`, or delete it first",
                self.shown()
            ));
        }
        fs::create_dir_all(folder.join("src"))
            .and_then(|()| fs::write(folder.join("Cargo.toml"), manifest))
            .and_then(|()| fs::write(folder.join("src/lib.rs"), code))
            .map_err(|error| format!("`{}` couldn't be written: {error}", self.shown()))
    }
}

/// Whether `base` is the folder of an application's code.
fn check_base(base: &Path) -> Result<(), String> {
    if base.join("src").is_dir() {
        return Ok(());
    }
    Err(
        "there is no `src` folder here: run the command from the application's own folder, where its code is"
            .to_owned(),
    )
}

/// A typed path from the application's folder, when it is in it.
fn inside(base: &Path, path: &Path) -> Option<PathBuf> {
    let mut found = PathBuf::new();
    for part in path.strip_prefix(base).unwrap_or(path).components() {
        match part {
            Component::Normal(part) => found.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(found)
}

/// Whether the code under `src` declares a struct called `name`.
pub(super) fn declares(base: &Path, name: &str) -> bool {
    let declared = |line: &str| {
        line.split_once("struct ")
            .and_then(|(_, rest)| rest.strip_prefix(name))
            .is_some_and(|rest| !rest.starts_with(|ch: char| ch.is_alphanumeric() || ch == '_'))
    };
    let mut folders = vec![base.join("src")];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                folders.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs")
                && fs::read_to_string(path).is_ok_and(|code| code.lines().any(declared))
            {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::{Source, declares};

    /// The folder of an application, deleted with the test that made it.
    struct Folder(PathBuf);

    impl std::ops::Deref for Folder {
        type Target = Path;

        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// An application's folder with these files, all empty.
    fn application(files: &[&str]) -> Folder {
        let base = std::env::temp_dir().join(format!("navis-source-{}", laravel::str::random(12)));
        fs::create_dir_all(base.join("src")).unwrap();
        for file in files {
            let file = base.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
        }
        Folder(base)
    }

    #[track_caller]
    fn assert_lines(base: &Path, path: Option<&str>, expected: &[(&str, &str)]) {
        let source = Source::new(base, path.map(Path::new), "posts").unwrap();
        let expected: Vec<(String, String)> = expected
            .iter()
            .map(|(file, line)| ((*file).to_owned(), (*line).to_owned()))
            .collect();
        assert_eq!(source.lines(), expected);
    }

    #[test]
    fn the_lines_go_in_the_nearest_module_that_exists() {
        let base = application(&["src/lib.rs", "src/admin/mod.rs", "src/shop.rs"]);
        assert_lines(&base, None, &[("src/admin/mod.rs", "pub mod posts;")]);
        assert_lines(&base, Some("src/shop"), &[("src/shop.rs", "pub mod posts;")]);
        assert_lines(&base, Some("./src"), &[("src/lib.rs", "pub mod posts;")]);
        assert_lines(
            &base,
            Some("src/admin/blog/articles.rs"),
            &[
                ("src/admin/blog/mod.rs", "pub mod articles;"),
                ("src/admin/mod.rs", "pub mod blog;"),
            ],
        );
        assert_lines(
            &base,
            base.join("src/shop").to_str(),
            &[("src/shop.rs", "pub mod posts;")],
        );

        let base = application(&["src/main.rs"]);
        assert_lines(
            &base,
            None,
            &[
                ("src/admin/mod.rs", "pub mod posts;"),
                ("src/main.rs", "pub mod admin;"),
            ],
        );
    }

    #[test]
    fn a_folder_the_code_cant_reach_is_refused() {
        let base = application(&["src/lib.rs"]);
        for path in ["app", "../other/src", "src/../app", "/tmp", "."] {
            let error = Source::new(&base, Some(Path::new(path)), "posts").unwrap_err();
            assert!(error.contains("isn't under `src`"), "{path}: {error}");
        }
        for path in ["src/my-admin", "src/Admin", "src/type", "src/admin/my-posts.rs"] {
            let error = Source::new(&base, Some(Path::new(path)), "posts").unwrap_err();
            assert!(error.contains("can't be a module"), "{path}: {error}");
        }
        let error = Source::new(&base.join("src"), None, "posts").unwrap_err();
        assert!(error.contains("no `src` folder"), "{error}");
    }

    #[test]
    fn a_struct_is_found_anywhere_in_the_code() {
        let base = application(&["src/lib.rs", "src/models/data.rs"]);
        fs::write(base.join("src/models/data.rs"), "#[model]\npub struct Data {\n}\n").unwrap();
        assert!(declares(&base, "Data"));
        assert!(!declares(&base, "Dat") && !declares(&base, "Datum"));
    }

    #[test]
    fn what_exists_is_never_written_over() {
        let base = application(&["src/lib.rs", "src/admin/tags/mod.rs"]);
        let source = Source::new(&base, None, "posts").unwrap();
        source.write("first").unwrap();
        let error = source.write("second").unwrap_err();
        assert!(error.contains("`src/admin/posts.rs` already exists"), "{error}");
        assert_eq!(fs::read_to_string(base.join("src/admin/posts.rs")).unwrap(), "first");

        let error = Source::new(&base, None, "tags").unwrap().write("x").unwrap_err();
        assert!(error.contains("`src/admin/tags/mod.rs` already exists"), "{error}");
        assert!(!base.join("src/admin/tags.rs").exists());
    }
}

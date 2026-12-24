use std::path::Path;
use std::{env, fs, io};

/// The panel's script is kept in files by topic, `resources/script/<name>.js`, and served as one,
/// joined here in this order: `start` first, then what the others use, `page` last. Listeners of
/// one event run in the order the files add them.
const SCRIPT: [&str; 27] = [
    "start",
    "shared",
    "theme",
    "hints",
    "requests",
    "cells",
    "drag",
    "tables",
    "row-order",
    "live",
    "search",
    "notices",
    "progress",
    "bell",
    "sections",
    "unsaved",
    "dropdowns",
    "filters",
    "files",
    "fields",
    "selects",
    "options",
    "calendar",
    "dialogs",
    "precognition",
    "steps-and-tabs",
    "page",
];

// Rebuild when a view, an asset, the script or a translation changes: they are embedded in the
// crate.
fn main() -> io::Result<()> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=resources/views");
    println!("cargo::rerun-if-changed=resources/script");
    println!("cargo::rerun-if-changed=public");
    println!("cargo::rerun-if-changed=lang");
    join_script()
}

/// Writes the joined script to `OUT_DIR/script/navis.js`, and to `OUT_DIR/script.rs` the
/// expression that embeds that directory, which the panel includes: `embed!` takes a literal path.
fn join_script() -> io::Result<()> {
    let out = env::var("OUT_DIR").map_err(io::Error::other)?;
    let directory = Path::new(&out).join("script");
    let mut script = String::new();
    for name in SCRIPT {
        script += &fs::read_to_string(format!("resources/script/{name}.js"))?;
        script.push('\n');
    }
    fs::create_dir_all(&directory)?;
    fs::write(directory.join("navis.js"), script)?;
    fs::write(
        Path::new(&out).join("script.rs"),
        format!("laravel::embed!({directory:?})"),
    )
}

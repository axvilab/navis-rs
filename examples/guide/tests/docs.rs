//! The Rust code of the pages in the folders of `docs/` is code of this crate, so a page can't
//! show what doesn't compile.

use std::fs;
use std::path::{Path, PathBuf};

const SOURCES: &str = concat!(
    include_str!("../src/app.rs"),
    include_str!("../src/bookings.rs"),
    include_str!("../src/choices.rs"),
    include_str!("../src/kits.rs"),
    include_str!("../src/shipments.rs"),
    include_str!("../src/start/app.rs"),
    include_str!("../src/start/enter.rs"),
    include_str!("../src/start/generated.rs"),
    include_str!("../src/start/overview.rs"),
    include_str!("../src/start/supplier.rs"),
    include_str!("../src/user.rs"),
    include_str!("../src/values.rs"),
    include_str!("../database/migrations/2026_12_17_000003_create_suppliers_table.rs"),
    include_str!("../database/migrations/2026_12_24_000008_create_navis_views_table.rs"),
);

#[test]
fn the_code_of_the_pages_is_code_of_this_crate() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let sources = squeeze(SOURCES);
    let blocks: Vec<_> = pages_in_folders(&docs)
        .into_iter()
        .flat_map(|page| rust_blocks(&page).into_iter().map(move |block| (page.clone(), block)))
        .collect();
    assert!(!blocks.is_empty(), "no Rust code found in {}", docs.display());

    let missing: Vec<_> = blocks
        .iter()
        // `// …` stands for the code a page leaves out
        .filter(|(_, block)| block.split("// …").any(|piece| !sources.contains(&squeeze(piece))))
        .map(|(page, block)| format!("{}:\n{block}", page.display()))
        .collect();
    assert!(
        missing.is_empty(),
        "code that isn't in examples/guide/src:\n\n{}",
        missing.join("\n\n")
    );
}

/// `navis/tests/docs.rs` holds the code of the pages directly in `docs/`.
fn pages_in_folders(docs: &Path) -> Vec<PathBuf> {
    entries(docs)
        .filter(|path| path.is_dir())
        .flat_map(|folder| entries(&folder).collect::<Vec<_>>())
        .filter(|path| path.extension().is_some_and(|extension| extension == "md"))
        .collect()
}

fn entries(folder: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        .map(|entry| entry.expect("an entry of a folder").path())
}

fn rust_blocks(page: &Path) -> Vec<String> {
    let text = fs::read_to_string(page).expect("a page");
    text.split("```rust\n")
        .skip(1)
        .filter_map(|rest| rest.split_once("```"))
        .map(|(block, _)| block.to_owned())
        .collect()
}

/// A page may break lines where the source doesn't.
fn squeeze(code: &str) -> String {
    code.split_whitespace().collect()
}

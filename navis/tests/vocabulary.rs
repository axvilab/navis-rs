//! One word for one thing: a public method of the panel is never named after a word the
//! panel's vocabulary has replaced, unless it is the deprecated alias kept for the old name.

use std::fs;
use std::path::Path;

/// Names a public method may not have, each with the word to use instead.
const NEVER: &[(&str, &str)] = &[
    ("url", "link"),
    ("open_in_new_tab", "new_tab"),
    ("copy", "copyable"),
    ("row_action_look", "row_action_content"),
    ("visible", "allowed"),
    ("notification", "notice"),
    ("notify", "Notice::send"),
];

/// Starts of names that say the same as `without_*`.
const NEVER_PREFIX: &[(&str, &str)] = &[("hide_", "without_"), ("disable_", "without_"), ("no_", "without_")];

fn sources(dir: &Path, found: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

/// The name of the public method a line declares, if it declares one.
fn method(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix("pub ")?;
    let rest = rest.strip_prefix("const ").unwrap_or(rest);
    let rest = rest.strip_prefix("async ").unwrap_or(rest);
    let rest = rest.strip_prefix("fn ")?;
    let end = rest.find(|ch: char| !(ch.is_alphanumeric() || ch == '_'))?;
    Some(&rest[..end])
}

/// Whether the attributes right above line `at` mark it deprecated.
fn deprecated(lines: &[&str], at: usize) -> bool {
    lines[..at]
        .iter()
        .rev()
        .map(|line| line.trim())
        .take_while(|line| {
            line.starts_with("#[") || line.starts_with("///") || line.starts_with("//") || line.ends_with(')')
        })
        .any(|line| line.starts_with("#[deprecated"))
}

#[test]
fn no_public_method_is_named_after_a_replaced_word() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    let mut wrong = Vec::new();
    for file in files {
        let text = fs::read_to_string(&file).expect("a source file");
        let lines: Vec<&str> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            let Some(name) = method(line) else {
                continue;
            };
            let instead = NEVER
                .iter()
                .find(|(never, _)| name == *never)
                .map(|(_, instead)| *instead)
                .or_else(|| {
                    NEVER_PREFIX
                        .iter()
                        .find(|(prefix, _)| name.starts_with(prefix))
                        .map(|(_, instead)| *instead)
                });
            if let Some(instead) = instead
                && !deprecated(&lines, at)
            {
                let place = file.strip_prefix(&root).unwrap_or(&file).display();
                wrong.push(format!("{place}:{}: `{name}`, the vocabulary says `{instead}`", at + 1));
            }
        }
    }
    assert!(wrong.is_empty(), "names the vocabulary replaced:\n{}", wrong.join("\n"));
}

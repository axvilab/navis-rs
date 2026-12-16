//! One word for one thing: a public method of the panel is never named after a word the
//! panel's vocabulary has replaced, unless it is the deprecated alias kept for the old name.
//! And one shape for a switch: a builder's method takes no `bool`. What the panel gives by
//! default goes with `without_*()`, an opt-in is a method with no argument, a condition from
//! data is `.when(..)`; only a setting layered panel, form or table, field takes a `bool`.

use std::fs;
use std::path::Path;

/// Names a public method may not have, each with the word to use instead.
const NEVER: &[(&str, &str)] = &[
    ("url", "link"),
    ("open_in_new_tab", "new_tab"),
    ("copy", "copyable"),
    ("row_action_look", "row_action_content"),
    ("visible", "allowed"),
    ("visible_to", "allowed"),
    ("notification", "notice"),
    ("notify", "Notice::send"),
    ("summarize", "footer_sum"),
    ("associate", "attach"),
    ("dissociate", "detach"),
];

/// The settings layered panel → form or table → field: the nearest one wins, so a `false` on a
/// field or a form can switch off what the panel switched on.
const LAYERED: &[&str] = &[
    "extreme_page_links",
    "remember",
    "remember_lists",
    "close_on_click_away",
    "warn_unsaved",
    "precognitive",
    "creatable_pickers",
    "editable_pickers",
    "creatable",
    "editable",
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

/// Whether the attributes right above line `at` mark it deprecated. They run back to the end
/// of the item before, an attribute over several lines included.
fn deprecated(lines: &[&str], at: usize) -> bool {
    lines[..at]
        .iter()
        .rev()
        .map(|line| line.trim())
        .take_while(|line| {
            line.starts_with("//")
                || !(line.is_empty() || line.ends_with('{') || line.ends_with('}') || line.ends_with(';'))
        })
        .any(|line| line.starts_with("#[deprecated"))
}

/// The parameters of the function declared on line `at`, which may run over several lines.
fn parameters(lines: &[&str], at: usize) -> String {
    let signature: String = lines[at..].iter().take(12).copied().collect::<Vec<_>>().join(" ");
    let Some(start) = signature.find('(') else {
        return String::new();
    };
    let mut depth = 0;
    for (offset, ch) in signature[start..].char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return signature[start + 1..start + offset].to_owned();
        }
    }
    String::new()
}

#[test]
fn no_builder_method_takes_a_bool_unless_layered() {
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
            let parameters = parameters(&lines, at);
            let builder = parameters.starts_with("self") || parameters.starts_with("mut self");
            let allowed = LAYERED.contains(&name) || name == "when" || deprecated(&lines, at);
            if builder && parameters.contains(": bool") && !allowed {
                let place = file.strip_prefix(&root).unwrap_or(&file).display();
                wrong.push(format!(
                    "{place}:{}: `{name}` takes a `bool`; a default goes with `without_*()`, an opt-in \
                     takes no argument, a condition from data is `.when(..)`",
                    at + 1
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "builder methods that take a bool:\n{}",
        wrong.join("\n")
    );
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

//! `#[navis::resource]` and `#[navis::page]` refuse, as the code compiles, an address the panel
//! takes itself. The attributes keep their own lists of those; this holds them to the panel's
//! routes, so a route added to one is added to the other.

use std::collections::BTreeSet;

/// The text of every `"/.."` in the routes the panel writes; those it writes under each resource's
/// and page's address with `{resource}` in front, as they are reached.
fn routes() -> Vec<String> {
    let panel = include_str!("../src/panel.rs");
    let (_, routing) = panel.split_once(".routing().web(").expect("the panel's routes");
    let (routing, _) = routing.split_once("route.fallback(").expect("the routes' end");
    let (own, under) = routing
        .split_once("for slug in &slugs")
        .expect("the routes under each slug");
    let paths = |code: &str| -> Vec<String> {
        code.split('"')
            .skip(1)
            .step_by(2)
            .filter(|text| text.starts_with('/'))
            .map(str::to_owned)
            .collect()
    };
    let under = paths(under)
        .into_iter()
        .map(|path| format!("/{{resource}}{}", path.trim_end_matches('/')));
    paths(own).into_iter().chain(under).collect()
}

/// The words of `const name: [&str; _] = [..];` in `code`.
fn list(code: &str, name: &str) -> BTreeSet<String> {
    let (_, rest) = code.split_once(&format!("const {name}: [&str; ")).expect("the list");
    let (_, rest) = rest.split_once("= [").expect("the list's start");
    let (list, _) = rest.split_once("];").expect("the list's end");
    list.split('"').skip(1).step_by(2).map(str::to_owned).collect()
}

/// [`list`] of the macros.
fn macro_list(name: &str) -> BTreeSet<String> {
    list(include_str!("../../navis-macros/src/lib.rs"), name)
}

#[test]
fn the_commands_know_the_panels_own_addresses() {
    assert_eq!(
        list(include_str!("../src/commands/names.rs"), "RESERVED"),
        macro_list("RESERVED")
    );
}

#[test]
fn the_panels_own_addresses_are_the_ones_its_routes_take() {
    let mut own = BTreeSet::new();
    let mut taken = BTreeSet::new();
    for route in routes() {
        let parts: Vec<&str> = route.split('/').skip(1).collect();
        let under_resource = match parts.as_slice() {
            ["{resource}", "{key}", part, ..] | ["{resource}", part, ..] => Some(*part),
            // An address of the application's begins with a letter or a digit: `_search` is nobody's.
            [part, ..] if !part.is_empty() && !part.starts_with(['{', '_']) => {
                own.insert((*part).to_owned());
                None
            }
            _ => None,
        };
        if let Some(part) = under_resource.filter(|part| !part.starts_with(['{', '_'])) {
            taken.insert(part.to_owned());
        }
    }
    assert_eq!(
        macro_list("RESERVED"),
        own,
        "navis-macros' RESERVED against the panel's routes"
    );
    assert_eq!(
        macro_list("TAKEN"),
        taken,
        "navis-macros' TAKEN against the routes under a resource"
    );
}

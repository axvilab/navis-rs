//! Where a request came from and where a page goes back to: the addresses the routes build.

use super::*;

/// The value of `name` in the request's own query, such as the `back` of a record's page: the
/// table it was opened from.
pub(super) fn query_param(request: &Request, name: &str) -> Option<String> {
    form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .find(|(sent, _)| sent == name)
        .map(|(_, value)| value.into_owned())
}

/// The request's own page, where its forms go and come back to, still naming the related list a
/// record's page was opened from, whose limits hold on it.
pub(super) fn here_in_list(request: &Request) -> String {
    match query_param(request, "via") {
        Some(via) => format!("{}?via={}", request.path(), crate::table::list::encode(&via)),
        None => request.path().to_owned(),
    }
}

/// Whether the request came from a form in a modal or a drawer: the script fetches the form into
/// the page's overlay and sends it from there.
pub(super) fn from_dialog(request: &Request) -> bool {
    request.header("hx-request") == Some("true")
        && matches!(
            request.header("hx-target"),
            Some("nv-overlay" | "nv-dialog-form" | "nv-overlay-pick" | "nv-pick-form")
        )
}

/// The fields a Precognition request asks to have checked, as a step's "Next" sends it: the
/// form, with `Precognition: true` and the fields of the steps so far in
/// `Precognition-Validate-Only`. Its input is validated, and nothing else runs. `None` for any
/// other request. The framework's own Precognition, a route's `precognitive()`, takes these
/// headers too.
pub(super) fn precognitive(request: &Request) -> Option<Vec<String>> {
    if request.header("precognition") != Some("true") {
        return None;
    }
    let only = request.header("precognition-validate-only").unwrap_or_default();
    Some(
        only.split(',')
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

/// The answer to a Precognition request with nothing wrong, as the framework's.
pub(super) fn precognition_success() -> Response {
    StatusCode::NO_CONTENT
        .into_response()
        .with_header("Precognition", "true")
        .with_header("Precognition-Success", "true")
}

/// Whether the script sent a form on its own page: one with a file field, so that a form sent
/// back with what is wrong keeps the files chosen. It wants the form alone back, or where to go.
pub(super) fn from_page_script(request: &Request) -> bool {
    request.header("hx-request") == Some("true") && request.header("hx-target") == Some("nv-page-form")
}

/// The path and query of `back`, an address a request names to go back to, when a redirect can
/// carry it: printable ASCII, as the panel writes its addresses, and no backslash.
pub(super) fn sent_back(back: &str) -> Option<&str> {
    Some(local_part(back)).filter(|local| carried(local))
}

/// `back`, an address a row action names to come back to, when it is a page of the panel on this
/// site: any page, as a button that runs an action may stand on any. An address the panel only
/// takes an action at, where a page was drawn in answer to one, is none to open.
pub(super) fn panel_page(state: &State, request: &Request, back: &str) -> Option<String> {
    let local = back.strip_prefix(request.origin().as_str()).unwrap_or(back);
    let local = local.split('#').next().unwrap_or(local);
    if !inside_panel(local, &state.0.path) {
        return None;
    }
    let rest = local.strip_prefix(&state.0.url("/")).unwrap_or_default();
    let path = rest.split('?').next().unwrap_or(rest);
    let takes_actions = matches!(
        path.split('/').collect::<Vec<_>>().as_slice(),
        [_, "actions" | "bulk", _]
    );
    (!takes_actions).then(|| local.to_owned())
}

/// Whether a header can carry the address `local`: nothing a browser writes encoded, such as a
/// line break, and no backslash, which browsers read as `/`.
fn carried(local: &str) -> bool {
    local.chars().all(|c| (c.is_ascii_graphic() || c == ' ') && c != '\\')
}

/// The table to come back to after a form: the address in `back` when it is this resource's
/// table, with its search, sort and page; else the plain table.
pub(super) fn back_to(state: &State, resource: &dyn AnyResource, back: Option<&str>) -> String {
    let table = state.0.url(&format!("/{}", resource.info().slug));
    back.and_then(sent_back)
        .filter(|local| {
            *local == table
                || local.starts_with(&format!("{table}?"))
                || is_view_page(&table, local)
                || lists_here(state, resource, local)
        })
        .map_or(table, str::to_owned)
}

/// The page a form or a record's page of `resource` goes back to: the one of the panel that
/// `named` names, as the rows of a list among a page's blocks name that page, or the one under a
/// dialog; else the table the request came from, as [`back_to`] takes it.
pub(super) fn back_on(state: &State, resource: &dyn AnyResource, request: &Request, named: Option<&str>) -> String {
    let under = || came_from(request).filter(|_| from_dialog(request)).map(local_part);
    named
        .or_else(under)
        .and_then(|page| page_of_lists(state, request, page))
        .unwrap_or_else(|| back_to(state, resource, named.or_else(|| came_from(request))))
}

/// `page` when it is one of the panel a list of records may be on: a page the application wrote,
/// the dashboard among them, or a resource's screen with blocks of its own.
pub(super) fn page_of_lists(state: &State, request: &Request, page: &str) -> Option<String> {
    use crate::screen::Which;

    let local = panel_page(state, request, page)?;
    let path = local.split('?').next().unwrap_or(&local);
    let Some(rest) = path.strip_prefix(&state.0.url("/")).filter(|rest| !rest.is_empty()) else {
        return state.0.dashboard.map(|_| local);
    };
    let screen = |slug: &str, which| {
        let resource = state.0.resources.get(slug);
        resource.is_some_and(|resource| resource.has_screen(which))
    };
    let written = |slug: &str, page: &str| {
        let address = (slug.to_owned(), page.to_owned());
        state.0.resource_pages.contains_key(&address)
    };
    let holds = match rest.split('/').collect::<Vec<_>>().as_slice() {
        [slug] => state.0.pages.contains_key(*slug) || screen(slug, Which::List),
        [slug, "create"] => screen(slug, Which::Create),
        [slug, key] => written(slug, key) || screen(slug, Which::Record),
        [slug, _, "edit"] => screen(slug, Which::Edit),
        [slug, _, page] => written(slug, page),
        _ => false,
    };
    holds.then_some(local)
}

/// Whether `local` is the own page of one of the records of the table at `table`, which its
/// form goes back to when opened from there.
fn is_view_page(table: &str, local: &str) -> bool {
    let Some(rest) = local.strip_prefix(&format!("{table}/")) else {
        return false;
    };
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    !path.is_empty() && !path.contains('/') && !matches!(path, "create" | "export")
}

/// The key, as an address writes it, of the record whose edit page or own page `local` is, in
/// the table at `table`.
fn record_page_key<'a>(table: &str, local: &'a str) -> Option<&'a str> {
    let rest = local.strip_prefix(&format!("{table}/"))?;
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [key, "edit"] if !key.is_empty() => Some(key),
        [key] if !key.is_empty() && !matches!(*key, "create" | "export") => Some(key),
        _ => None,
    }
}

/// The key, as an address writes it, of the record whose edit page, own page or a page the
/// application wrote for it `local` is, in the table at `table`.
pub(super) fn any_record_page_key<'a>(state: &State, table: &str, local: &'a str) -> Option<&'a str> {
    record_page_key(table, local).or_else(|| written_record_page_key(state, table, local))
}

/// The key, as an address writes it, of the record whose page the application wrote `local` is,
/// in the table at `table`: `/{resource}/{key}/{page}`.
fn written_record_page_key<'a>(state: &State, table: &str, local: &'a str) -> Option<&'a str> {
    let rest = local.strip_prefix(&format!("{table}/"))?;
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    let slug = table.rsplit('/').next()?;
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [key, page] if !key.is_empty() => state
            .0
            .resource_pages
            .get(&(slug.to_owned(), (*page).to_owned()))
            .filter(|page| page.record.is_some())
            .map(|_| *key),
        _ => None,
    }
}

/// The address in the `back` of `local`'s own query: the table a record's page was opened from.
pub(super) fn back_of(local: &str) -> Option<String> {
    let query = local.split_once('?')?.1;
    let query = query.split('#').next().unwrap_or(query);
    form_urlencoded::parse(query.as_bytes())
        .find(|(name, _)| name == "back")
        .map(|(_, value)| value.into_owned())
}

/// Whether the panel's page at `local` shows a related list of `resource`'s records: another
/// resource's edit page, or the list's own page.
pub(super) fn lists_here(state: &State, resource: &dyn AnyResource, local: &str) -> bool {
    let Some(rest) = local.strip_prefix(&state.0.url("/")) else {
        return false;
    };
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    let model = resource.info().model;
    let lists = |slug: &str, relation: Option<&str>| {
        state.0.resources.get(slug).is_some_and(|parent| {
            parent
                .lists()
                .iter()
                .any(|list| list.related == model && relation.is_none_or(|name| name == list.relation))
        })
    };
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [slug, _, "edit"] => lists(slug, None),
        ["related", slug, _, relation] => lists(slug, Some(relation)),
        [slug, key] => !matches!(*key, "create" | "export") && lists(slug, None),
        _ => false,
    }
}

/// The address of the related list `relation` of the record with this key of the resource at
/// `slug`: the list's own page.
pub(super) fn related_url(state: &State, slug: &str, key: &str, relation: &str) -> String {
    state.0.url(&format!(
        "/related/{slug}/{}/{relation}",
        crate::table::list::encode_segment(key)
    ))
}

/// The address of the own page of the record with this key of the resource at `slug`; none
/// for a key its page can't have (see [`crate::table::list::view_url`]).
pub(super) fn view_url(state: &State, slug: &str, key: &str) -> Option<String> {
    crate::table::list::view_url(&state.0.url(&format!("/{slug}")), key)
}

/// The address of the form of the record with this key of the resource at `slug`.
pub(super) fn edit_url(state: &State, slug: &str, key: &str) -> String {
    state
        .0
        .url(&format!("/{slug}/{}/edit", crate::table::list::encode_segment(key)))
}

/// Where the records of `resource` open on their own page: as the resource says; else, when it
/// has no cards or related lists, which a dialog leaves out, in the kind of dialog its form edits
/// them in; else as the panel does.
pub(super) fn view_place(state: &State, resource: &dyn AnyResource) -> Place {
    if let Some(place) = resource.view_place().flatten() {
        return place;
    }
    match resource.place(true) {
        Place::Page => state.0.view_in,
        dialog if resource.lists().is_empty() => dialog,
        _ => state.0.view_in,
    }
}

/// What opens a form: a link to its page, which the script fetches into the overlay when the
/// form opens in a dialog.
pub(super) fn opener(url: &str, place: Place) -> Value {
    match place {
        Place::Page => serde_json::json!({}),
        Place::Modal | Place::Drawer => serde_json::json!({
            "hx-get": url,
            "hx-target": "#nv-overlay",
            // A list's own `hx-select` would pick nothing of the dialog.
            "hx-select": "unset",
            "hx-swap": "innerHTML",
            "hx-push-url": "false",
        }),
    }
}

/// The address the user came to a form from: the page that fetched it, else the one that linked
/// to it.
pub(super) fn came_from(request: &Request) -> Option<&str> {
    request.header("hx-current-url").or_else(|| request.header("referer"))
}

/// The path and query of the address `url`, without its scheme and host.
pub(super) fn local_part(url: &str) -> &str {
    match url.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("/", |at| &rest[at..]),
        None => url,
    }
}

/// Whether `local`, a path with an optional query, is a page of the panel at `path`. Never one
/// with a backslash or a control character: browsers read `/\host` as `//host`, another site.
/// Nor one with a `..` in its path, which they take out, leaving the panel, nor one a redirect
/// can't carry.
pub(super) fn inside_panel(local: &str, path: &str) -> bool {
    !local.contains("://")
        && local.starts_with('/')
        && !local.starts_with("//")
        && carried(local)
        && !climbs(local)
        && (local == path || local.starts_with(&format!("{path}/")) || local.starts_with(&format!("{path}?")))
}

/// Whether the path of `local` has a segment a browser resolves away, `.` or `..`, written
/// plainly or encoded.
fn climbs(local: &str) -> bool {
    let path = local.split(['?', '#']).next().unwrap_or(local);
    path.split('/')
        .map(|segment| segment.to_ascii_lowercase().replace("%2e", "."))
        .any(|segment| segment == "." || segment == "..")
}

/// How the window of `resource`'s form or record looks, for the record called `title`, or
/// for a new one.
pub(super) fn window_view(
    state: &State,
    lang: &str,
    resource: &dyn AnyResource,
    of: WindowOf,
    title: Option<String>,
) -> Value {
    let i18n = &state.0.i18n;
    let info = resource.info();
    let mut args = vec![
        ("label", info.label(i18n, lang).to_lowercase()),
        ("plural", info.plural(i18n, lang).to_lowercase()),
    ];
    if let Some(title) = title {
        args.push(("title", title));
    }
    let window = resource.window(of).cloned().unwrap_or_default();
    window.view(&crate::i18n::Names { i18n, lang }, 1, &args)
}

/// Gives a template the window `window`. On a page of its own its heading, description and icon
/// are the page's, whose breadcrumbs and title in the browser's tab keep their short names.
pub(super) fn window_shown(data: &mut Value, window: Value, dialog: bool) {
    if !dialog {
        for (own, name) in [
            ("heading", "heading"),
            ("description", "subheading"),
            ("icon", "heading_icon"),
        ] {
            if !window[own].is_null() {
                data[name] = window[own].clone();
            }
        }
    }
    data["window"] = window;
}

#[cfg(test)]
mod tests {
    use super::{inside_panel, local_part, sent_back};

    #[test]
    fn only_an_address_a_redirect_carries_is_gone_back_to() {
        assert_eq!(
            sent_back("http://localhost/admin/products?search=a%0Ab"),
            Some("/admin/products?search=a%0Ab")
        );
        assert_eq!(sent_back("/admin/products?search=a\nb"), None);
        assert_eq!(sent_back("/admin/products?search=\u{44f}"), None);
        assert_eq!(sent_back("/\\evil.example"), None);
    }

    #[test]
    fn only_panel_pages_are_followed_after_sign_in() {
        assert_eq!(
            local_part("http://localhost/admin/products?page=2"),
            "/admin/products?page=2"
        );
        assert_eq!(local_part("http://localhost"), "/");
        assert!(inside_panel("/admin/products?page=2", "/admin"));
        assert!(inside_panel("/admin", "/admin"));
        assert!(!inside_panel("/administrator", "/admin"));
        assert!(!inside_panel("/", "/admin"));
        assert!(!inside_panel("https://evil.example/admin/x", "/admin"));
        assert!(!inside_panel("//evil.example/admin", "/admin"));
        // A panel at the root of its host takes every local address, and still no other host.
        assert!(inside_panel("/products?page=2", ""));
        assert!(inside_panel("/", ""));
        assert!(!inside_panel("//evil.example/x", ""));
        assert!(!inside_panel("https://evil.example/x", ""));
        // Browsers read `/\` as `//`.
        assert!(!inside_panel("/\\evil.example", ""));
        assert!(!inside_panel("/\\/evil.example", ""));
        assert!(!inside_panel("/admin/\\evil", "/admin"));
        assert!(!inside_panel("/\tevil.example", ""));
        // Nothing but an address from the root of the host.
        for local in ["", "?page=2", "evil.example", "%2F%2Fevil.example", "%2Fadmin"] {
            assert!(!inside_panel(local, ""), "{local}");
            assert!(!inside_panel(local, "/admin"), "{local}");
        }
        // Browsers take `..` out of a path, encoded or not.
        for local in [
            "/admin/../secret",
            "/admin/%2e%2E/secret",
            "/admin/.%2e/secret",
            "/admin/./products",
            "/admin/..",
        ] {
            assert!(!inside_panel(local, "/admin"), "{local}");
        }
        assert!(inside_panel("/admin/products?search=../a", "/admin"));
        assert!(inside_panel("/admin/products/1..2", "/admin"));
        // What stays encoded stays a path on this host.
        assert!(inside_panel("/%2Fevil.example", ""));
    }
}

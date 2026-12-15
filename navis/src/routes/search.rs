//! The panel's search: one page of results from every resource, the menu and the application's
//! own handlers, and the same as a list for the box in the top bar.

use std::any::Any;
use std::future::poll_fn;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::pin;
use std::task::Poll;

use super::*;
use crate::menu::{Items, Link, arranged};
use crate::page::{ErasedPage, KeptParts};
use crate::search::{SearchResult, SearchTerm};

/// How many records of one resource are shown, and how many entries of the menu.
const EACH: usize = 5;

/// How many records are shown in all: past them no other resource is asked.
const RECORDS: usize = 25;

/// How many results of one of the application's handlers are shown.
const OWN: usize = 10;

/// `GET {panel}/_search?q=..`: what the user may open that matches what they typed. Asked for its
/// part `list`, as the box in the top bar does, the results alone, as the box's options.
pub(crate) async fn search<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (_, request) = split(raw).await?;
    let is_list = query_param(&request, PART).as_deref() == Some("list");
    let visit = if is_list {
        enter_quietly(&auth, &state, &request).await?
    } else {
        enter(&auth, &state, &request).await?
    };
    let visit = match visit {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let term = SearchTerm::typed(&query_param(&request, "q").unwrap_or_default());
    let found = if term.is_enough() {
        find(&state, &visit, &request, &term).await
    } else {
        Found::default()
    };
    let url = state.0.url("/_search");
    let results = serde_json::json!({
        "term": &*term,
        "asked": term.is_enough(),
        "url": format!("{url}?q={}", crate::table::list::encode(&term)),
        "count": found.groups.iter().map(|group| group.results.len()).sum::<usize>(),
        "groups": found.groups,
        "unasked": found.unasked,
        "failed": found.failed,
    });
    if is_list {
        return Ok(view(
            "navis::search.list",
            serde_json::json!({ "lang": visit.lang, "search": results }),
        )
        .into_response());
    }
    let page = Page {
        title: state.0.i18n.get(&visit.lang, "Search", &[]),
        current: "/_search",
    };
    let mut data = shell::context(&state.0, &visit.visitor(), &page);
    // The page has the box itself.
    data["panel_search"] = Value::Null;
    data["search_url"] = Value::from(url);
    data["search"] = results;
    Ok(view("navis::search.page", data).into_response())
}

/// What a search found.
#[derive(Default)]
struct Found {
    groups: Vec<Group>,
    /// What the application's own handlers found, shown after the resources' groups.
    own: Vec<Group>,
    /// The resources not asked, as enough records were found before them.
    unasked: Vec<Value>,
    /// Whether a source failed: what the others found is still shown.
    failed: bool,
}

/// The results under one heading.
#[derive(serde::Serialize)]
struct Group {
    label: String,
    results: Vec<Value>,
    /// What opens everything the heading's table finds, and whether there may be more than shown.
    all: Option<Value>,
    full: bool,
}

/// What the user may open that matches `term`: the menu's entries, the records of each resource
/// in the menu, and what the application's own handlers find.
async fn find<U>(state: &State, visit: &Visit<U>, request: &Request, term: &SearchTerm) -> Found {
    let nothing = Items::default();
    let menu: Vec<Link<'_>> = arranged(&state.0, &visit.resources, &visit.pages, &nothing)
        .into_iter()
        .flat_map(|(_, nodes)| nodes)
        .flat_map(|node| std::iter::once(node.link).chain(node.children))
        .collect();
    let mut found = Found::default();
    found.in_menu(state, visit, &menu, term);
    let resources = menu
        .iter()
        .filter_map(Link::resource)
        .filter(|info| info.in_search)
        .filter_map(|info| state.0.resources.get(&info.slug))
        .filter(|resource| resource.searches());
    let mut left = RECORDS;
    for resource in resources {
        let listed = searched(state, visit, resource.as_ref(), term);
        if left == 0 {
            found.unasked.push(listed);
            continue;
        }
        let limit = left.min(EACH);
        match caught(records(state, visit, request, resource.as_ref(), term, limit)).await {
            Ok(results) if results.is_empty() => {}
            Ok(results) => {
                left -= results.len();
                found.groups.push(Group {
                    label: resource.info().plural(&state.0.i18n, &visit.lang),
                    full: results.len() == limit,
                    all: Some(listed),
                    results: results.into_iter().filter_map(shown).collect(),
                });
            }
            Err(error) => found.fail(error),
        }
    }
    for source in state.0.search.iter().flatten() {
        match caught(asked(source, request, term)).await {
            Ok(results) => found.add_own(state, visit, results),
            Err(error) => found.fail(error),
        }
    }
    found.groups.append(&mut found.own);
    found
}

impl Found {
    /// The resources and pages of the menu whose name, in the reader's language or in English,
    /// holds `term`.
    fn in_menu<U>(&mut self, state: &State, visit: &Visit<U>, menu: &[Link<'_>], term: &str) {
        let i18n = &state.0.i18n;
        let term = term.to_lowercase();
        let results: Vec<Value> = menu
            .iter()
            .filter_map(|link| match link {
                Link::Resource(info) => Some((info.slug.as_str(), info.plural.as_str(), info.icon)),
                Link::Page(slug, page) => Some((slug, page.label, page.icon.unwrap_or(crate::Icon::File))),
                Link::Item(..) => None,
            })
            .filter_map(|(slug, name, icon)| {
                let label = i18n.get(&visit.lang, name, &[]);
                let matches = [name, &label].iter().any(|name| name.to_lowercase().contains(&term));
                matches.then(|| SearchResult::new(label, state.0.url(&format!("/{slug}"))).icon(icon))
            })
            .take(EACH)
            .filter_map(shown)
            .collect();
        if !results.is_empty() {
            self.groups.push(Group {
                label: i18n.get(&visit.lang, "Menu", &[]),
                results,
                all: None,
                full: false,
            });
        }
    }

    /// What one of the application's handlers found, each result under the heading it names.
    fn add_own<U>(&mut self, state: &State, visit: &Visit<U>, results: Vec<SearchResult>) {
        for result in results.into_iter().take(OWN) {
            let heading = result.group.as_deref().unwrap_or("Other results");
            let label = state.0.i18n.get(&visit.lang, heading, &[]);
            let Some(result) = shown(result) else { continue };
            match self.own.iter_mut().find(|group| group.label == label) {
                Some(group) => group.results.push(result),
                None => self.own.push(Group {
                    label,
                    results: vec![result],
                    all: None,
                    full: false,
                }),
            }
        }
    }

    fn fail(&mut self, error: laravel::Error) {
        laravel::report(error);
        self.failed = true;
    }
}

/// A result as the templates draw it; `None` when its address leads to no web page.
fn shown(result: SearchResult) -> Option<Value> {
    Some(serde_json::json!({
        "title": result.title,
        "url": crate::url::link_address(result.url)?,
        "description": result.description.filter(|text| !text.trim().is_empty()),
        "icon": result.icon.svg("nv-icon"),
    }))
}

/// The state of a resource's table that searches for `term`.
fn searching(term: &SearchTerm) -> ListState {
    ListState {
        search: term.to_string(),
        page: 1,
        ..ListState::default()
    }
}

/// The link that opens the resource's table with the same search: "All in Orders".
fn searched<U>(state: &State, visit: &Visit<U>, resource: &dyn AnyResource, term: &SearchTerm) -> Value {
    let info = resource.info();
    let name = info.plural(&state.0.i18n, &visit.lang);
    serde_json::json!({
        "label": state.0.i18n.get(&visit.lang, "All in :name", &[("name", name.clone())]),
        "name": name,
        "url": searching(term).url(&state.0.url(&format!("/{}", info.slug))),
    })
}

/// The first `limit` records of `resource` that hold `term` and that the user may view.
async fn records<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    resource: &dyn AnyResource,
    term: &SearchTerm,
    limit: usize,
) -> laravel::Result<Vec<SearchResult>> {
    let info = resource.info();
    let url = state.0.url(&format!("/{}", info.slug));
    let cx = ViewContext {
        lang: &visit.lang,
        i18n: &state.0.i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &url,
        here: &url,
        plural: &info.plural,
        columns: &Choices::default(),
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
    resource.search(request, &searching(term), limit, &cx).await
}

/// What one of the application's handlers finds, its arguments extracted from the request with
/// the visit's context and the term.
async fn asked(
    source: &crate::search::Source,
    request: &Request,
    term: &SearchTerm,
) -> laravel::Result<Vec<SearchResult>> {
    let Some(KeptParts(parts)) = request.extension::<KeptParts>() else {
        return Err(laravel::Error::msg(
            "Navis: the panel's search runs only from its own route",
        ));
    };
    let mut parts = parts.clone();
    parts.extensions.insert(ErasedPage::current(request)?);
    parts.extensions.insert(term.clone());
    (source.run)(parts).await
}

/// `work`, a panic in it an error: a resource whose `title` reads a relation its query doesn't
/// load panics, and must not take the other results with it.
async fn caught<T>(work: impl Future<Output = laravel::Result<T>>) -> laravel::Result<T> {
    let mut work = pin!(work);
    poll_fn(|cx| {
        catch_unwind(AssertUnwindSafe(|| work.as_mut().poll(cx)))
            .unwrap_or_else(|panic| Poll::Ready(Err(laravel::Error::msg(said(panic.as_ref())))))
    })
    .await
}

/// What a panic said, for the log.
fn said(panic: &(dyn Any + Send)) -> String {
    let message = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("no message");
    format!("Navis: a source of the panel's search panicked: {message}")
}

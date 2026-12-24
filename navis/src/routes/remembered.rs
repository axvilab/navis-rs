//! What a user left a resource's list or a table of rows at, kept in their session for the next
//! time they open it where the table remembers.

use super::*;
use crate::table::list::{AnyData, TableView};

/// The session key of the lists' states.
const LISTS_KEY: &str = "navis.lists";

/// The longest state kept; a list left at a longer one opens as it does by itself.
const LONGEST: usize = 2000;

/// Each list's state as its address writes it, after the key of the user whose it is, by the
/// list's address, or by its data's name for a table of rows.
type Lists = BTreeMap<String, (Value, String)>;

/// Whether the page sent `request` by itself, for a part of the list: it says nothing of where the
/// user is, and the session is saved whole, so it must not write there.
pub(super) fn in_background(request: &Request) -> bool {
    query_param(request, PART).is_some() || fetches_options(request) || request.prefetch()
}

/// The answer to `request` for the list of the resource at `slug`, whose address, `asked`, says
/// nothing of the table: a redirect to the state its user left it at. `None` when there is none,
/// the list doesn't remember, or the user goes back to a page, which shows as it was.
///
/// Read without [`enter`], which takes the notices out of the session: they are for the page the
/// redirect leads to.
pub(super) async fn reopened<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    request: &Request,
    slug: &str,
    asked: &ListState,
) -> laravel::Result<Option<Response>> {
    let resource = state.0.resources.get(slug);
    let Some(resource) = resource.filter(|resource| resource.remembers(state.0.remember_lists)) else {
        return Ok(None);
    };
    let restored = request.header("hx-history-restore-request") == Some("true");
    if asked.written_out || restored || in_background(request) {
        return Ok(None);
    }
    let url = state.0.url(&format!("/{slug}"));
    let session = request.session()?;
    let Some((owner, left)) = session.get::<Lists>(LISTS_KEY).and_then(|mut lists| lists.remove(&url)) else {
        return Ok(None);
    };
    let Ok(visit) = let_in(auth, state, request, false).await? else {
        return Ok(None);
    };
    if !visit.resources.iter().any(|visible| visible == slug) || key_of(visit.user.as_ref())? != owner {
        return Ok(None);
    }
    let choices = Choices::default();
    let cx = visit.table_context(state, &url, &resource.info().plural, &choices);
    let Some(address) = resource.reopened(request, asked, &left, &cx).await? else {
        return Ok(None);
    };
    session.reflash();
    // With what else the address says, such as a page's own filters.
    let address = match request.uri().query().filter(|query| !query.is_empty()) {
        Some(query) => format!("{address}&{query}"),
        None => address,
    };
    Ok(Some(Redirect::to(address).into_response()))
}

/// Keeps the state `table` is shown at under `key`, the address of a resource's list or the name
/// of a table of rows, or nothing where it is what the list opens with by itself, or where the
/// list doesn't `remembers`.
pub(super) fn remember<U: PanelUser>(
    visit: &Visit<U>,
    request: &Request,
    remembers: bool,
    (url, table): (&str, &TableView),
) -> laravel::Result<()> {
    if in_background(request) {
        return Ok(());
    }
    let session = request.session()?;
    let mut lists: Lists = session.get(LISTS_KEY).unwrap_or_default();
    let left = match &table.left_at {
        Some(left) if remembers && left.len() <= LONGEST => Some((key_of(visit.user.as_ref())?, left.clone())),
        _ => None,
    };
    if lists.get(url) == left.as_ref() {
        return Ok(());
    }
    match left {
        Some(left) => lists.insert(url.to_owned(), left),
        None => lists.remove(url),
    };
    if lists.is_empty() {
        session.forget(LISTS_KEY);
    } else {
        session.put(LISTS_KEY, lists);
    }
    Ok(())
}

/// The answer to `request` for a page whose table of rows, `table`, kept under `name`, its
/// address says nothing of: a redirect to the state its user left it at. `None` as for
/// [`reopened`].
pub(super) fn reopened_rows<U: PanelUser>(
    visit: &Visit<U>,
    request: &Request,
    (table, name): (&dyn AnyData, &str),
    asked: &ListState,
    cx: &ViewContext<'_>,
) -> laravel::Result<Option<Response>> {
    if !table.remembers(cx.panel.remember_lists) {
        return Ok(None);
    }
    let restored = request.header("hx-history-restore-request") == Some("true");
    if asked.written_out || restored || in_background(request) {
        return Ok(None);
    }
    let session = request.session()?;
    let Some((owner, left)) = session.get::<Lists>(LISTS_KEY).and_then(|mut lists| lists.remove(name)) else {
        return Ok(None);
    };
    if key_of(visit.user.as_ref())? != owner {
        return Ok(None);
    }
    let Some(address) = table.reopened(request, asked, &left, cx)? else {
        return Ok(None);
    };
    session.reflash();
    // With what else the address says, such as a page's own filters.
    let address = match request.uri().query().filter(|query| !query.is_empty()) {
        Some(query) => format!("{address}&{query}"),
        None => address,
    };
    Ok(Some(Redirect::to(address).into_response()))
}

//! What a user left a resource's list at, kept in their session for the next time they open it
//! where the table remembers.

use super::*;
use crate::table::list::TableView;

/// The session key of the lists' states.
const LISTS_KEY: &str = "navis.lists";

/// The longest state kept; a list left at a longer one opens as it does by itself.
const LONGEST: usize = 2000;

/// Each list's state as its address writes it, after the key of the user whose it is, by the
/// list's address.
type Lists = BTreeMap<String, (Value, String)>;

/// Whether the page sent `request` by itself, for a part of the list: it says nothing of where the
/// user is, and the session is saved whole, so it must not write there.
fn in_background(request: &Request) -> bool {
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
    let cx = ViewContext {
        lang: &visit.lang,
        i18n: &state.0.i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &url,
        here: &url,
        plural: &resource.info().plural,
        columns: &Choices::default(),
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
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

/// Keeps the state `table`, the list of `resource` at `url`, is shown at, or nothing where it is
/// what the list opens with by itself, or where the list doesn't remember.
pub(super) fn remember<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    resource: &dyn AnyResource,
    (url, table): (&str, &TableView),
) -> laravel::Result<()> {
    if in_background(request) {
        return Ok(());
    }
    let session = request.session()?;
    let mut lists: Lists = session.get(LISTS_KEY).unwrap_or_default();
    let left = match &table.left_at {
        Some(left) if resource.remembers(state.0.remember_lists) && left.len() <= LONGEST => {
            Some((key_of(visit.user.as_ref())?, left.clone()))
        }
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

//! The views a user saved of a list: opening, saving and changing them. A view is opened by an
//! address of its own, which leads to the list as the view keeps it.

use super::*;
use crate::saved_views::{self, LONGEST_NAME, LONGEST_STATE, MOST, SavedView, Shown};

/// Whether the list of `resource` has views in this panel.
pub(super) fn has_views(state: &State, resource: &dyn AnyResource) -> bool {
    state.0.saved_views && resource.saves_views()
}

/// The columns chosen for the list, as a view keeps them.
fn columns_now(request: &Request, slug: &str) -> Choices {
    Choices::parse(request.cookie(&columns::cookie_name(slug)).as_deref())
}

fn kept_columns(choices: &Choices) -> laravel::Result<Option<String>> {
    if *choices == Choices::default() {
        return Ok(None);
    }
    Ok(Some(serde_json::to_string(choices)?))
}

/// What the list's page draws of its views, for a list shown at the address `here`; nothing where it
/// has none.
pub(super) async fn views_of<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    resource: &dyn AnyResource,
    here: &str,
) -> Value {
    if !has_views(state, resource) {
        return Value::Null;
    }
    let slug = &resource.info().slug;
    let views = match saved_views::list(visit.user.as_ref(), slug).await {
        Ok(views) => views,
        Err(error) => {
            tracing::error!(
                "Navis: the saved views can't be read: {error}. Their table is made by a migration with `navis::views_table!();`"
            );
            return Value::Null;
        }
    };
    let shown = ListState::from_query(here.split_once('?').map_or("", |(_, query)| query));
    let open = views.iter().find(|view| Some(view.id) == shown.view);
    let url = state.0.url(&format!("/{slug}/_views"));
    let changed = |view: &SavedView| {
        view.state != shown.kept() || Choices::parse(view.columns.as_deref()) != columns_now(request, slug)
    };
    serde_json::json!({
        "url": url,
        "open": open.map(|view| serde_json::json!({
            "name": view.name,
            "url": format!("{url}/{}", view.id),
            "changed": changed(view),
        })),
        "all": views.iter().map(|view| serde_json::json!({
            "name": view.name,
            "url": format!("{url}/{}", view.id),
            "open": Some(view.id) == shown.view,
        })).collect::<Vec<_>>(),
        "longest": LONGEST_NAME,
    })
}

/// The resource at `slug`, when its list has views and the user sees it.
fn viewed<'a, U: PanelUser>(state: &'a State, visit: &Visit<U>, slug: &str) -> laravel::Result<&'a dyn AnyResource> {
    let resource = resource_of(state, visit, slug)?.as_ref();
    if !has_views(state, resource) {
        return Err(laravel::abort(404));
    }
    Ok(resource)
}

/// The id an address names a view by.
fn id_of(id: &str) -> laravel::Result<i64> {
    id.parse().map_err(|_| laravel::abort(404))
}

/// `GET {panel}/{resource}/_views/{id}`: the list as the view keeps it.
pub(crate) async fn open_view<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, id)): Address<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    viewed(&state, &visit, &slug)?;
    let id = id_of(&id)?;
    let Some(view) = saved_views::find(visit.user.as_ref(), &slug, id).await? else {
        return Err(laravel::abort(404));
    };
    request.session()?.reflash();
    let list = ListState {
        view: Some(id),
        ..ListState::from_query(&view.state)
    };
    let response = Redirect::to(list.url(&state.0.url(&format!("/{slug}")))).into_response();
    let name = columns::cookie_name(&slug);
    Ok(match view.columns {
        Some(columns) => response.with_cookie(Cookie::new(name, columns).path(state.0.cookie_path()).forever()),
        None => response.without_cookie(Cookie::new(name, "").path(state.0.cookie_path())),
    })
}

/// What the menu of the views sends.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct ViewSent {
    #[serde(default)]
    name: Option<String>,
    /// The address the list is shown at.
    #[serde(default, rename = "_list")]
    list: Option<String>,
    /// What to do with a view there is.
    #[serde(default, rename = "_do")]
    what: Option<String>,
}

impl ViewSent {
    /// The list as a view keeps it; `None` for an address too long to keep.
    fn shown(&self, request: &Request, slug: &str) -> laravel::Result<Option<Shown>> {
        let list = self.list.as_deref().unwrap_or_default();
        let state = ListState::from_query(list.split_once('?').map_or("", |(_, query)| query)).kept();
        let columns = kept_columns(&columns_now(request, slug))?;
        Ok((state.len() <= LONGEST_STATE).then_some(Shown { state, columns }))
    }
}

/// `POST {panel}/{resource}/_views`: saves the list as it is shown under a name.
pub(crate) async fn save_view<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address(slug): Address<String>,
    input: ValidRequest<ViewSent>,
) -> laravel::Result<Response> {
    let (sent, request) = input.into_parts();
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    viewed(&state, &visit, &slug)?;
    let user = visit.user.as_ref();
    let views = saved_views::list(user, &slug).await?;
    let named = name_of(&sent, &views, None);
    let (name, shown) = match (named, sent.shown(&request, &slug)?) {
        (Err(why), _) => return refused(&state, &visit, &request, &slug, &sent, why).await,
        (_, None) => return refused(&state, &visit, &request, &slug, &sent, TOO_LONG).await,
        _ if views.len() >= MOST => return refused(&state, &visit, &request, &slug, &sent, TOO_MANY).await,
        (Ok(name), Some(shown)) => (name, shown),
    };
    let id = saved_views::save(user, &slug, &name, shown).await?;
    let notice = Notice::new(Color::Success, state.0.i18n.get(&visit.lang, "The view is saved", &[]));
    let url = state.0.url(&format!("/{slug}/_views/{id}"));
    back_with(&state.0, &request, vec![notice], url).await
}

/// `POST {panel}/{resource}/_views/{id}`: renames the view, has it keep the list as it is shown now,
/// or deletes it.
pub(crate) async fn change_view<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, id)): Address<(String, String)>,
    input: ValidRequest<ViewSent>,
) -> laravel::Result<Response> {
    let (sent, request) = input.into_parts();
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    viewed(&state, &visit, &slug)?;
    let id = id_of(&id)?;
    let user = visit.user.as_ref();
    let views = saved_views::list(user, &slug).await?;
    if !views.iter().any(|view| view.id == id) {
        return Err(laravel::abort(404));
    }
    let open = state.0.url(&format!("/{slug}/_views/{id}"));
    let (said, next) = match sent.what.as_deref() {
        Some("delete") => {
            saved_views::delete(user, &slug, id).await?;
            ("The view is deleted", state.0.url(&format!("/{slug}")))
        }
        Some("save") => {
            let Some(shown) = sent.shown(&request, &slug)? else {
                return refused(&state, &visit, &request, &slug, &sent, TOO_LONG).await;
            };
            saved_views::replace(user, &slug, id, shown).await?;
            ("The view is saved", open)
        }
        Some("rename") => {
            let name = match name_of(&sent, &views, Some(id)) {
                Ok(name) => name,
                Err(why) => return refused(&state, &visit, &request, &slug, &sent, why).await,
            };
            saved_views::rename(user, &slug, id, &name).await?;
            // The list stays as it is, with changes nobody saved yet.
            ("The view is renamed", list_of(&state, &slug, &sent))
        }
        _ => return Err(laravel::abort(422)),
    };
    let notice = Notice::new(Color::Success, state.0.i18n.get(&visit.lang, said, &[]));
    back_with(&state.0, &request, vec![notice], next).await
}

const TOO_LONG: &str = "This list has too much set to be saved.";
const TOO_MANY: &str = "You have as many views of this list as there may be. Delete one first.";

/// The name sent, or why no view of the user's may have it.
fn name_of(sent: &ViewSent, views: &[SavedView], own: Option<i64>) -> Result<String, &'static str> {
    let name = sent.name.as_deref().unwrap_or_default().trim();
    if name.is_empty() {
        return Err("Give the view a name.");
    }
    if name.chars().count() > LONGEST_NAME {
        return Err("The name is too long.");
    }
    let lower = name.to_lowercase();
    if views
        .iter()
        .any(|view| Some(view.id) != own && view.name.to_lowercase() == lower)
    {
        return Err("You have a view of this name.");
    }
    Ok(name.to_owned())
}

/// The list as it was shown.
fn list_of(state: &State, slug: &str, sent: &ViewSent) -> String {
    let query = sent.list.as_deref().and_then(|list| list.split_once('?'));
    ListState::from_query(query.map_or("", |(_, query)| query)).url(&state.0.url(&format!("/{slug}")))
}

/// Back to the list, with why nothing was saved.
async fn refused<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    slug: &str,
    sent: &ViewSent,
    why: &str,
) -> laravel::Result<Response> {
    let notice = Notice::new(Color::Warning, state.0.i18n.get(&visit.lang, why, &[]));
    back_with(&state.0, request, vec![notice], list_of(state, slug, sent)).await
}

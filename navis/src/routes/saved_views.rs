//! The views a user saved of a list: opening, saving and changing them. A view is opened by an
//! address of its own, which leads to the list as the view keeps it.

use super::*;
use crate::saved_views::{self, LONGEST_NAME, LONGEST_STATE, MOST, SavedView, Shown};

/// Whether the list of `resource` has views in this panel.
pub(super) fn has_views(state: &State, resource: &dyn AnyResource) -> bool {
    state.0.saved_views && resource.saves_views()
}

fn columns_now(request: &Request, slug: &str) -> Choices {
    Choices::parse(request.cookie(&columns::cookie_name(slug)).as_deref())
}

/// The user's views of the list; `None` where it has none, or they can't be read.
pub(super) async fn views_for<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    resource: &dyn AnyResource,
) -> Option<Vec<SavedView>> {
    if !has_views(state, resource) || fetches_options(request) {
        return None;
    }
    let views = saved_views::list(visit.user.as_ref(), &resource.info().slug).await;
    views.map_err(|error| cant_read(&error)).ok()
}

fn cant_read(error: &laravel::Error) {
    tracing::error!(
        "Navis: the saved views can't be read: {error}. Their table is made by a migration with `navis::views_table!();`"
    );
}

/// The answer to `request` for the list at `slug`, whose address, `asked`, says nothing of the table:
/// a redirect to the list as the view the user has it open with keeps it. `None` when there is no such
/// view, or the user goes back to a page, which shows as it was.
///
/// Read without [`enter`], as [`reopened`] is.
pub(super) async fn opened_with_view<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    request: &Request,
    slug: &str,
    asked: &ListState,
) -> laravel::Result<Option<Response>> {
    let resource = state.0.resources.get(slug);
    if !resource.is_some_and(|resource| has_views(state, resource.as_ref())) {
        return Ok(None);
    }
    let restored = request.header("hx-history-restore-request") == Some("true");
    if asked.written_out || !asked.is_plain() || restored || in_background(request) {
        return Ok(None);
    }
    let Ok(visit) = let_in(auth, state, request, false).await? else {
        return Ok(None);
    };
    if !visit.resources.iter().any(|visible| visible == slug) {
        return Ok(None);
    }
    match saved_views::default(visit.user.as_ref(), slug).await {
        Ok(Some(view)) => Ok(Some(shown_as(state, request, slug, view)?)),
        Ok(None) => Ok(None),
        Err(error) => {
            cant_read(&error);
            Ok(None)
        }
    }
}

/// To the list as `view` keeps it.
fn shown_as(state: &State, request: &Request, slug: &str, view: SavedView) -> laravel::Result<Response> {
    request.session()?.reflash();
    let list = ListState {
        view: Some(view.id),
        ..ListState::from_query(&view.state)
    };
    let response = Redirect::to(list.url(&state.0.url(&format!("/{slug}")))).into_response();
    Ok(with_columns(response, state, slug, view.columns))
}

/// Whether one of `views` is what the user has the list open with.
pub(super) fn opens_with_view<U: PanelUser>(visit: &Visit<U>, views: &[SavedView]) -> laravel::Result<bool> {
    let user = crate::bell::key_of(visit.user.as_ref())?;
    Ok(views.iter().any(|view| view.is_default && view.user_key == user))
}

/// Whether the user may share views of the lists.
fn may_share<U: PanelUser>(state: &State, visit: &Visit<U>) -> bool {
    let may = state.0.share_views.as_ref();
    may.is_some_and(|may| may(visit.user.as_ref()))
}

/// What the list's page draws of `views`, for a list shown at the address `here`.
pub(super) fn views_menu<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    (slug, here): (&str, &str),
    views: &[SavedView],
) -> laravel::Result<Value> {
    let user = crate::bell::key_of(visit.user.as_ref())?;
    let shares = may_share(state, visit);
    let shown = ListState::from_address(here);
    let url = state.0.url(&format!("/{slug}/_views"));
    let item = |view: &SavedView| {
        serde_json::json!({
            "name": view.name,
            "url": format!("{url}/{}", view.id),
            "open": Some(view.id) == shown.view,
            "own": view.user_key == user,
            "first": view.user_key == user && view.is_default,
            "shared": view.is_shared,
        })
    };
    let open = views.iter().find(|view| Some(view.id) == shown.view).map(|view| {
        let mut open = item(view);
        let columns = Choices::parse(view.columns.as_deref());
        open["changed"] = Value::from(view.state != shown.kept() || columns != columns_now(request, slug));
        open["may_change"] = Value::from(view.user_key == user || shares);
        open["may_share"] = Value::from(shares || view.is_shared);
        open
    });
    let (own, shared): (Vec<&SavedView>, Vec<_>) = views.iter().partition(|view| view.user_key == user);
    Ok(serde_json::json!({
        "url": url,
        "open": open,
        "own": own.into_iter().map(item).collect::<Vec<_>>(),
        "shared": shared.into_iter().map(item).collect::<Vec<_>>(),
        "longest": LONGEST_NAME,
    }))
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
    let views = saved_views::list(visit.user.as_ref(), &slug).await?;
    let Some(view) = views.into_iter().find(|view| view.id == id) else {
        return Err(laravel::abort(404));
    };
    shown_as(&state, &request, &slug, view)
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
    /// The list as it was shown.
    fn list(&self) -> ListState {
        ListState::from_address(self.list.as_deref().unwrap_or_default())
    }

    /// The list as a view keeps it; `None` for an address too long to keep.
    fn shown(&self, request: &Request, slug: &str) -> laravel::Result<Option<Shown>> {
        let state = self.list().kept();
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
    let key = crate::bell::key_of(user)?;
    let mut views = saved_views::list(user, &slug).await?;
    views.retain(|view| view.user_key == key);
    let refuse = |why| refused(&state, &visit, &request, &slug, &sent, why);
    let name = match name_of(&sent, &views, None) {
        Ok(name) => name,
        Err(why) => return refuse(why).await,
    };
    let Some(shown) = sent.shown(&request, &slug)? else {
        return refuse(TOO_LONG).await;
    };
    if views.len() >= MOST {
        return refuse(TOO_MANY).await;
    }
    let id = saved_views::save(user, &slug, &name, shown).await?;
    let notice = Notice::new(Color::Success, state.0.i18n.get(&visit.lang, "The view is saved", &[]));
    let url = state.0.url(&format!("/{slug}/_views/{id}"));
    back_with(&state.0, &request, vec![notice], url).await
}

/// `POST {panel}/{resource}/_views/{id}`: renames the view, has it keep the list as it is shown now,
/// deletes it, shares it, or has the list open with it.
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
    let mut views = saved_views::list(user, &slug).await?;
    let Some(view) = views.iter().find(|view| view.id == id).cloned() else {
        return Err(laravel::abort(404));
    };
    let own = view.user_key == crate::bell::key_of(user)?;
    let shares = may_share(&state, &visit);
    if !own && !shares {
        return Err(laravel::abort(403));
    }
    // A name is told apart from the others of the same user.
    views.retain(|other| other.user_key == view.user_key);
    let list = state.0.url(&format!("/{slug}"));
    // The list as it was shown, of no view any more.
    let without = ListState {
        view: None,
        written_out: true,
        ..sent.list()
    };
    let open = format!("{list}/_views/{id}");
    let (said, next) = match sent.what.as_deref() {
        Some("delete") => {
            saved_views::delete(id).await?;
            ("The view is deleted", without.url(&list))
        }
        Some("save") => {
            let Some(shown) = sent.shown(&request, &slug)? else {
                return refused(&state, &visit, &request, &slug, &sent, TOO_LONG).await;
            };
            saved_views::replace(id, shown).await?;
            ("The view is saved", open)
        }
        Some("rename") => {
            let name = match name_of(&sent, &views, Some(id)) {
                Ok(name) => name,
                Err(why) => return refused(&state, &visit, &request, &slug, &sent, why).await,
            };
            saved_views::rename(id, &name).await?;
            // The list stays as it is, with changes nobody saved yet.
            ("The view is renamed", sent.list().url(&list))
        }
        Some("open_with") if own => {
            saved_views::open_with(user, &slug, Some(id)).await?;
            ("The list opens with this view now", sent.list().url(&list))
        }
        Some("open_without") if own => {
            saved_views::open_with(user, &slug, None).await?;
            ("The list opens without a view again", sent.list().url(&list))
        }
        Some("share") if shares => {
            saved_views::share(id, true).await?;
            ("Everyone who sees this list has the view now", sent.list().url(&list))
        }
        Some("unshare") => {
            saved_views::share(id, false).await?;
            // Somebody else's isn't here for this user any more.
            let next = if own { sent.list() } else { without };
            ("The view isn't shared any more", next.url(&list))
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
    back_with(
        &state.0,
        request,
        vec![notice],
        sent.list().url(&state.0.url(&format!("/{slug}"))),
    )
    .await
}

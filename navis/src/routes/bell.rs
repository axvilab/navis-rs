//! The bell: the notices kept for the user, in its list and on a page of their own.

use super::*;
use crate::bell::{self, Kept};

/// Says that a request comes from the bell's list, which gets the list back and not a page.
const FROM_BELL: &str = "navis-bell";

/// `GET {panel}/_notices/count`: how many aren't read, for the script, which asks while the page is
/// open. Someone who signed out in another tab has none.
pub(crate) async fn notice_count<U: PanelUser>(auth: Auth<U>, request: Request) -> laravel::Result<Response> {
    request.session()?.reflash();
    let count = match auth.user().await? {
        Some(user) if user.can_access_panel() => bell::unread(&user).await?,
        _ => 0,
    };
    Ok(Json(count).into_response())
}

/// `GET {panel}/_notices/latest`: what the bell's list shows.
pub(crate) async fn latest_notices<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    match enter_quietly(&auth, &state, &request).await? {
        Ok(visit) => latest(&state, &visit, &request).await,
        Err(response) => Ok(response),
    }
}

async fn latest<U: PanelUser>(state: &State, visit: &Visit<U>, request: &Request) -> laravel::Result<Response> {
    let user = visit.user.as_ref();
    let kept = bell::list(user, None, bell::LATEST).await?;
    let data = serde_json::json!({
        "lang": visit.lang,
        "read_back": null,
        "read_url": state.0.url("/_notices/read"),
        "unread": bell::unread(user).await?,
        "kept_for_user": views(state, visit, request, kept).await?,
    });
    Ok(view("navis::partials.bell-latest", data).into_response())
}

#[laravel::query]
pub(crate) struct Older {
    /// The id of the last notice of the page before.
    #[serde(default)]
    before: Option<i64>,
}

/// `GET {panel}/_notices`: the page of all of them.
pub(crate) async fn notices<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Query(asked): Query<Older>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let user = visit.user.as_ref();
    // One more than the page shows tells whether there are older ones.
    let mut kept = bell::list(user, asked.before, bell::PER_PAGE + 1).await?;
    let has_older = kept.len() as u64 > bell::PER_PAGE;
    kept.truncate(bell::PER_PAGE as usize);
    let older = kept
        .last()
        .filter(|_| has_older)
        .map(|last| state.0.url(&format!("/_notices?before={}", last.id)));
    let title = state.0.i18n.get(&visit.lang, "Notifications", &[]);
    let page = Page {
        title,
        current: "/_notices",
    };
    let mut data = shell::context(&state.0, &visit.visitor(), &page);
    data["read_back"] = Value::from(request.uri().path_and_query().map(ToString::to_string));
    data["read_url"] = Value::from(state.0.url("/_notices/read"));
    data["unread"] = Value::from(bell::unread(user).await?);
    data["older"] = Value::from(older);
    data["kept_for_user"] = Value::from(views(&state, &visit, &request, kept).await?);
    Ok(view("navis::notices", data).into_response())
}

/// `GET {panel}/_notices/{id}`: marks the notice as read and goes where its link leads.
pub(crate) async fn open_notice<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(id): Params<i64>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter_quietly(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let user = visit.user.as_ref();
    let Some(kept) = bell::find(user, id).await? else {
        return Err(laravel::abort(404));
    };
    bell::mark_read(user, Some(id)).await?;
    let url = kept.notice.link.and_then(|(_, url)| crate::url::link_address(url));
    Ok(Redirect::to(url.unwrap_or_else(|| state.0.url("/_notices"))).into_response())
}

#[laravel::input]
#[validate(anyone)]
pub(crate) struct ReadSent {
    /// The one that was read; all of them without it.
    #[serde(default)]
    id: Option<i64>,
    /// The page it was marked on.
    #[serde(default)]
    back: Option<String>,
}

/// `POST {panel}/_notices/read`: marks one notice as read, or all of them.
pub(crate) async fn read_notices<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter_quietly(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let sent: ReadSent = request.validate().await?;
    bell::mark_read(visit.user.as_ref(), sent.id).await?;
    if request.header(FROM_BELL).is_some() {
        return latest(&state, &visit, &request).await;
    }
    let back = sent.back.and_then(|back| panel_page(&state, &request, &back));
    Ok(Redirect::to(back.unwrap_or_else(|| state.0.url("/_notices"))).into_response())
}

/// The notices as the templates draw them, in the reader's language.
async fn views<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    mut kept: Vec<Kept>,
) -> laravel::Result<Vec<Value>> {
    for kept in &mut kept {
        settle_notices(&state.0, request, [&mut kept.notice]).await?;
    }
    let formats = crate::format::Formats::new(&visit.lang);
    let now = laravel::now().timestamp();
    Ok(kept
        .into_iter()
        .map(|kept| {
            let mut view = shell::translated(&state.0, &visit.lang, kept.notice).view(0);
            view["id"] = Value::from(kept.id);
            view["is_read"] = Value::from(kept.is_read);
            view["open_url"] = Value::from(state.0.url(&format!("/_notices/{}", kept.id)));
            view["at"] = Value::from(kept.at.to_string());
            view["ago"] = Value::from(formats.since(kept.at, now));
            view
        })
        .collect())
}

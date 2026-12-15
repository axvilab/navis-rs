//! The batches of queued jobs that notices follow: how far they are, and stopping one.

use laravel::queue::BatchId;

use super::*;
use crate::progress::{self, Followed};

/// `GET {panel}/_batches/{batch}`: for the script, how far these batches are, their ids
/// separated by commas, each as the notice it has now; without it, the question before the one
/// is stopped. A batch the user doesn't follow is as one there isn't.
pub(crate) async fn batches<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(batches): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    if request.header("hx-request") != Some("true") {
        return ask_to_stop(&auth, &state, &batches, &request).await;
    }
    let mut views = Vec::new();
    // Someone who signed out in another tab follows nothing, and isn't sent to sign in by a
    // request they didn't make.
    let visit = match auth.check().await? {
        true => enter_quietly(&auth, &state, &request).await?.ok(),
        false => None,
    };
    if let Some(visit) = visit {
        let user = key_of(visit.user.as_ref())?;
        for id in batches.split(',').filter_map(|id| id.parse().ok()).take(progress::MOST) {
            if let Some(mut followed) = progress::find(&request, &user, id).await? {
                settle_notices(&state.0, &request, [followed.notice_mut()]).await?;
                views.push(shell::drawn(followed.tell(&state.0, &visit.lang))?);
            }
        }
    }
    Ok(Json(views).into_response())
}

/// The batch `id` the visitor follows; a 404 when they follow none by it.
async fn followed<U: PanelUser>(visit: &Visit<U>, id: &str, request: &Request) -> laravel::Result<Followed> {
    let followed = match id.parse::<BatchId>() {
        Ok(id) => progress::find(request, &key_of(visit.user.as_ref())?, id).await?,
        Err(_) => None,
    };
    followed.ok_or_else(|| laravel::abort(404))
}

/// The page that asks before a batch is stopped, without the script. A batch that has ended
/// meanwhile has nothing to stop: back to the page, whose notice says how it ended.
async fn ask_to_stop<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    id: &str,
    request: &Request,
) -> laravel::Result<Response> {
    let visit = match enter(auth, state, request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let followed = followed(&visit, id, request).await?;
    let back = came_from(request)
        .and_then(|page| panel_page(state, request, local_part(page)))
        .unwrap_or_else(|| state.0.url("/"));
    if !followed.may_stop() {
        return Ok(Redirect::to(back).into_response());
    }
    let text = |key: &str| state.0.i18n.get(&visit.lang, key, &[]);
    let title = text("Stop");
    let mut data = shell::context(
        &state.0,
        &visit.visitor(),
        &Page {
            title,
            current: "/_batches",
        },
    );
    data["action"] = Value::from(request.path());
    let names = crate::i18n::Names {
        i18n: &state.0.i18n,
        lang: &visit.lang,
    };
    data["window"] = crate::Window::new().view(&names, 1, &[]);
    data["question"] = Value::from(text("Stop this?"));
    data["explain"] = Value::from(text("What is done stays done; the rest won't run."));
    data["subject"] = Value::from(text(followed.title()));
    data["records"] = Value::Array(Vec::new());
    data["form_blocks"] = Value::Array(Vec::new());
    data["color"] = Value::from(Color::Danger.as_str());
    data["back_url"] = Value::from(back);
    data["in_dialog"] = Value::from(false);
    data["warn_unsaved"] = Value::from(false);
    Ok(view("navis::resources.action", data).into_response())
}

/// What the page that asks sends: where to go back to.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct StopSent {
    #[serde(default)]
    back: Option<String>,
}

/// `POST {panel}/_batches/{batch}`: stops it. The script gets its notice as it is now; without
/// it the page the user was on comes back, and shows it.
pub(crate) async fn stop_batch<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(id): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter_quietly(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let mut followed = followed(&visit, &id, &request).await?;
    if followed.may_stop() {
        followed.stop().await?;
    }
    settle_notices(&state.0, &request, [followed.notice_mut()]).await?;
    if request.header("hx-request") == Some("true") {
        return Ok(Json([shell::drawn(followed.tell(&state.0, &visit.lang))?]).into_response());
    }
    let sent: StopSent = request.validate().await?;
    let back = sent
        .back
        .and_then(|back| panel_page(&state, &request, &back))
        .unwrap_or_else(|| state.0.url("/"));
    Ok(Redirect::to(back).into_response())
}

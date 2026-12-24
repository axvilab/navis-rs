//! The batches of queued jobs that notices follow: whose each is, how far it is and how it ended.
//!
//! The session can't hold them. It is saved whole at the end of every request, the last one
//! winning, and a batch is followed for minutes, over many pages and tabs: a page that was on
//! its way when an action began a batch would put back the session from before it. So each
//! batch is a cookie of its own, encrypted as every cookie of the panel, holding the notice and
//! whose it is. Only an answer that changes a batch sends its cookie, and no answer sends
//! another's, so there is nothing to overwrite.

use std::sync::Arc;

use laravel::cookie::Cookie;
use laravel::http::{Next, Request, Response, middleware};
use laravel::queue::{Batch, BatchId};
use laravel::time::ToSpan;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::format::Formats;
use crate::panel::Settings;
use crate::shell::{self, Notice};
use crate::table::Color;

/// What the cookies of the batches are named by, before the batch's id.
const COOKIE: &str = "navis_batch_";

/// How many batches a user follows at once. A proxy limits how long a request's cookies may be,
/// so one more takes the place of the oldest.
pub(crate) const MOST: usize = 5;

/// How long the text of a cookie may be; its encryption doubles it. A longer notice is kept
/// without its buttons and its second line.
const LONGEST: usize = 700;

/// How long, in seconds, a batch none of whose jobs has run is waited for before the notice
/// tells the developer why.
const NO_WORKER: i64 = 15;

/// Where a request keeps whose it is, for a notice sent from anywhere in it.
const USER_KEY: &str = "navis.user";
/// Where a request keeps what it changed in the batches, for its answer's cookies.
const CHANGES_KEY: &str = "navis.batches";

/// How a notice follows a batch.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Follow {
    id: BatchId,
    /// What the notice's title says once every job has run well.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub then: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cancellable: bool,
    /// How many of how many jobs were done when the user stopped it. The batch can't say it
    /// later: it counts the jobs it skips as done.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stopped_at: Option<(u64, u64)>,
}

impl Follow {
    pub(crate) const fn new(id: BatchId) -> Self {
        Self {
            id,
            then: None,
            cancellable: false,
            stopped_at: None,
        }
    }

    /// What a notice that follows the batch shows besides its texts, before anyone asked how
    /// far the batch is: the script asks at once.
    pub(crate) fn view(&self, title: &str) -> Value {
        json!({ "label": title })
    }

    pub(crate) fn id(&self) -> String {
        self.id.to_string()
    }
}

/// A notice that follows a batch, as its cookie holds it.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Kept {
    /// The key of the user who may ask about the batch: nobody else who signs in with this
    /// browser.
    user: Value,
    notice: Notice,
    /// The user was told how it ended. It stays a while for the other tabs that follow it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    told: bool,
}

/// What a request did to the cookie of a batch.
type Change = (BatchId, Option<Kept>);

impl Kept {
    /// The cookie's text: the shortest that reads back as this.
    fn text(mut self) -> Option<String> {
        let mut text = self.written()?;
        if text.len() > LONGEST {
            tracing::warn!(
                "Navis: the notice “{}” follows a batch and is too long to be kept; it comes back without its body and its buttons",
                self.notice.title
            );
            self.notice.actions.clear();
            self.notice.body = None;
            text = self.written()?;
        }
        Some(text)
    }

    fn written(&self) -> Option<String> {
        let mut value = serde_json::to_value(self).ok()?;
        if let Some(Value::Object(notice)) = value.get_mut("notice") {
            notice.retain(|_, value| !value.is_null() && value != &json!([]) && value != &json!(false));
        }
        Some(value.to_string())
    }
}

/// Says whose request this is.
pub(crate) fn belongs_to(user: &Value) {
    laravel::context::add_hidden(USER_KEY, user);
}

/// Remembers a notice that follows a batch, for the user's next pages.
pub(crate) fn remember(notice: &Notice) {
    let (Some(follow), Some(user)) = (&notice.batch, laravel::context::get_hidden::<Value>(USER_KEY)) else {
        return;
    };
    let kept = Kept {
        user,
        notice: notice.clone(),
        told: false,
    };
    change((follow.id, Some(kept)));
}

fn change(change: Change) {
    let mut changes: Vec<Change> = laravel::context::get_hidden(CHANGES_KEY).unwrap_or_default();
    changes.push(change);
    laravel::context::add_hidden(CHANGES_KEY, changes);
}

/// Sends the cookies of the batches the request changed.
#[middleware]
pub(crate) async fn keep_batches(request: Request, next: Next, path: Arc<str>) -> Response {
    let mut known = ids(&request);
    let mut response = next.run(request).await;
    let Some(changes) = laravel::context::get_hidden::<Vec<Change>>(CHANGES_KEY) else {
        return response;
    };
    laravel::context::forget_hidden(CHANGES_KEY);
    let cookie = |id: BatchId, text: String| Cookie::new(format!("{COOKIE}{id}"), text).path(&*path);
    for (id, kept) in changes {
        known.retain(|other| *other != id);
        let told = kept.as_ref().is_some_and(|kept| kept.told);
        match kept.and_then(Kept::text) {
            Some(text) => {
                known.push(id);
                let lasts = if told { 1.hour() } else { 24.hours() };
                response = response.with_cookie(cookie(id, text).max_age(lasts));
            }
            None => response = response.without_cookie(cookie(id, String::new())),
        }
    }
    // An id begins with the time the batch was made.
    known.sort_unstable();
    for id in known.iter().take(known.len().saturating_sub(MOST)) {
        response = response.without_cookie(cookie(*id, String::new()));
    }
    response
}

/// The batches the request has cookies of, the oldest first.
fn ids(request: &Request) -> Vec<BatchId> {
    let mut ids: Vec<BatchId> = request
        .headers()
        .get_all("cookie")
        .iter()
        .filter_map(|header| header.to_str().ok())
        .flat_map(|header| header.split(';'))
        .filter_map(|cookie| cookie.trim().strip_prefix(COOKIE)?.split('=').next()?.parse().ok())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// A batch the user follows, as it is now.
pub(crate) struct Followed {
    kept: Kept,
    follow: Follow,
    batch: Batch,
}

/// The batches `user` follows, for a page to show. One that can't be read now is left out, as
/// the page doesn't fail for it.
pub(crate) async fn followed(request: &Request, user: &Value) -> Vec<Followed> {
    let mut all = Vec::new();
    for id in ids(request) {
        match find(request, user, id).await {
            Ok(Some(followed)) if !followed.kept.told => all.push(followed),
            Ok(_) => {}
            Err(error) => laravel::report(error),
        }
    }
    all
}

/// The batch `id`, when `user` follows it. One that is gone, as after `queue:prune-batches`, is
/// followed no more.
pub(crate) async fn find(request: &Request, user: &Value, id: BatchId) -> laravel::Result<Option<Followed>> {
    let kept = request
        .cookie(&format!("{COOKIE}{id}"))
        .and_then(|text| serde_json::from_str::<Kept>(&text).ok())
        .filter(|kept| kept.user == *user);
    let Some(kept) = kept else {
        return Ok(None);
    };
    let Some(follow) = kept.notice.batch.clone().filter(|follow| follow.id == id) else {
        return Ok(None);
    };
    let Some(batch) = laravel::queue::find_batch(id).await? else {
        change((id, None));
        return Ok(None);
    };
    Ok(Some(Followed { kept, follow, batch }))
}

/// How a batch stands.
enum Stage {
    Running,
    /// It had no jobs.
    Empty,
    Done,
    /// Every job ran, and some of them failed.
    SomeFailed,
    /// The user stopped it with so many of so many jobs done.
    StoppedAt(u64, u64),
    /// Its first failure cancelled it.
    JobFailed,
    /// The application cancelled it.
    Cancelled,
}

impl Followed {
    /// The title of its notice, not translated.
    pub(crate) fn title(&self) -> &str {
        &self.kept.notice.title
    }

    /// Whether the user may stop it, while there is something to stop.
    pub(crate) fn may_stop(&self) -> bool {
        self.follow.cancellable && matches!(self.stage(), Stage::Running)
    }

    fn stage(&self) -> Stage {
        let batch = &self.batch;
        if batch.is_cancelled() {
            return match self.follow.stopped_at {
                Some((done, total)) => Stage::StoppedAt(done, total),
                None if batch.has_failures() => Stage::JobFailed,
                None => Stage::Cancelled,
            };
        }
        match (batch.is_finished(), batch.total_jobs()) {
            (false, _) => Stage::Running,
            (true, 0) => Stage::Empty,
            (true, _) if batch.has_failures() => Stage::SomeFailed,
            (true, _) => Stage::Done,
        }
    }

    /// Its notice, for its buttons to be settled before it is shown.
    pub(crate) fn notice_mut(&mut self) -> &mut shell::Notice {
        &mut self.kept.notice
    }

    /// Cancels the batch and remembers how far it was.
    pub(crate) async fn stop(&mut self) -> laravel::Result<()> {
        let id = self.follow.id;
        laravel::queue::cancel_batch(id).await?;
        self.follow.stopped_at = Some((self.batch.processed_jobs(), self.batch.total_jobs()));
        self.kept.notice.batch = Some(self.follow.clone());
        change((id, Some(self.kept.clone())));
        if let Some(batch) = laravel::queue::find_batch(id).await? {
            self.batch = batch;
        }
        Ok(())
    }

    /// Its notice as a page shows it now, its buttons and its bar still to be drawn. Once that
    /// is the news of how the batch ended, the user is told, and no next page says it again.
    pub(crate) fn tell(&self, settings: &Settings, lang: &str) -> Value {
        let mut notice = shell::translated(settings, lang, self.kept.notice.clone());
        let then = notice.batch.take().and_then(|follow| follow.then);
        let formats = Formats::new(lang);
        #[allow(clippy::cast_precision_loss, reason = "a count of jobs")]
        let number = |count: u64| formats.number(count as f64, 0);
        let text = |key: &str, args: &[(&str, String)]| settings.i18n.get(lang, key, args);
        let (done, failed) = (self.batch.processed_jobs(), self.batch.failed_jobs());
        let mut bad = |color: Color, body: String| {
            notice.color = color;
            notice.icon = None;
            notice.body = Some(body);
            notice.markdown = false;
            notice.closes_after = None;
            notice.stays_open = true;
        };
        match self.stage() {
            Stage::Running => return self.running(settings, &notice),
            Stage::Done => match then {
                Some(then) => notice.title = then,
                None => {
                    notice.body = Some(text(":done done", &[("done", number(done))]));
                    notice.markdown = false;
                }
            },
            Stage::Empty => bad(Color::Info, text("There was nothing to do.", &[])),
            Stage::SomeFailed => bad(
                Color::Warning,
                text(
                    ":done done, :failed failed",
                    &[("done", number(done)), ("failed", number(failed))],
                ),
            ),
            Stage::StoppedAt(done, total) => bad(
                Color::Info,
                text(
                    "Stopped at :done of :total",
                    &[("done", number(done)), ("total", number(total))],
                ),
            ),
            Stage::JobFailed => bad(Color::Danger, text("Stopped: a job failed", &[])),
            Stage::Cancelled => bad(Color::Warning, text("Stopped", &[])),
        }
        if !self.kept.told {
            let mut kept = self.kept.clone();
            kept.told = true;
            change((self.follow.id, Some(kept)));
        }
        let mut view = notice.view(shell::close_after(settings));
        view["batch"] = Value::from(self.follow.id());
        view
    }

    /// The notice with how far the batch is.
    fn running(&self, settings: &Settings, notice: &Notice) -> Value {
        let batch = &self.batch;
        let mut view = notice.following(&self.follow);
        let progress = &mut view["progress"];
        progress["done"] = Value::from(batch.processed_jobs());
        progress["failed"] = Value::from(batch.failed_jobs());
        progress["total"] = Value::from(batch.total_jobs());
        let age = laravel::now().timestamp().as_second() - batch.created_at().as_second();
        progress["waiting"] =
            Value::from(cfg!(debug_assertions) && batch.processed_jobs() + batch.failed_jobs() == 0 && age > NO_WORKER);
        if self.follow.cancellable {
            progress["stop"] = Value::from(settings.url(&format!("/_batches/{}", self.follow.id)));
        }
        view
    }
}

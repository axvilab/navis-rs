//! The panel's own pages: signing in and out, the language, the dashboard.
//!
//! One file per part of the panel; this one holds the visit every page starts from and what the
//! routes share.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use laravel::auth::Auth;
use laravel::axum::extract::FromRequest;
use laravel::axum::http::request::Parts;
use laravel::hash::Password;
use laravel::http::Method;
use laravel::prelude::*;
use laravel::validation::{InvalidInput, ValidRequest, ValidationError, invalid};
use laravel::view::View;
use serde_json::Value;

use crate::form::{self, AfterSave, Condition, Money, Place, SectionView, Shapes};
use crate::i18n::Reader;
use crate::kind::{FieldContext, Fills, Reading};
use crate::panel::Density;
use crate::panel::State;
use crate::refusal::{self, Answer, Refusals};
use crate::relation::RelatedLayout;
use crate::resource::{
    ActionInfo, ActionPage, AnyResource, FieldRan, Given, Handler, Kind, Limits, ListBase, Ran, Saved, WindowOf, given,
    may_pick,
};
use crate::shell::{
    self, DENSITY_COOKIE, LANGUAGE_KEY, NEXT_KEY, NOTICES_KEY, Notice, Page, THEME_COOKIE, Theme, Visitor,
};
use crate::table::Color;
use crate::table::columns::{self, Choices};
use crate::table::list::{AnyData, ListParams, ListState, ViewContext};
use crate::user::PanelUser;
use laravel::cookie::Cookie;

mod account;
mod actions;
mod addresses;
mod batches;
mod bell;
mod cells;
mod data_tables;
mod editing;
mod field_actions;
mod import;
mod import_check;
mod import_write;
mod links;
mod list;
mod matching;
mod moves;
mod order;
mod overtaken;
mod pages;
mod picks;
mod precognition;
mod record;
mod record_lists;
mod related;
mod remembered;
mod rows;
mod save;
mod saved_views;
mod search;
mod session;
mod under;
mod waits;

pub(crate) use self::account::*;
pub(crate) use self::actions::*;
use self::addresses::*;
pub(crate) use self::batches::*;
pub(crate) use self::bell::*;
pub(crate) use self::cells::*;
use self::data_tables::*;
pub(crate) use self::editing::*;
pub(crate) use self::field_actions::*;
pub(crate) use self::import::*;
pub(crate) use self::import_check::*;
pub(crate) use self::import_write::*;
pub(crate) use self::links::*;
pub(crate) use self::list::*;
pub(crate) use self::matching::*;
use self::moves::*;
pub(crate) use self::order::*;
pub(crate) use self::overtaken::{DrawnField, marks_of};
use self::overtaken::{merge_changes, said_of_changes};
pub(crate) use self::pages::*;
pub(crate) use self::picks::*;
pub(crate) use self::precognition::*;
pub(crate) use self::record::*;
use self::record_lists::*;
pub(crate) use self::related::*;
use self::remembered::*;
use self::rows::*;
pub(crate) use self::save::*;
pub(crate) use self::saved_views::*;
pub(crate) use self::search::*;
pub(crate) use self::session::*;
pub(crate) use self::under::{Address, Under, nowhere};
pub(crate) use self::waits::*;

/// The request's parts, kept for a page's arguments to be extracted from as the framework
/// extracts a route handler's, and the request read from it, which keeps them too for a
/// resource's handlers.
async fn split(raw: laravel::axum::extract::Request) -> laravel::Result<(Parts, Request)> {
    let (parts, body) = raw.into_parts();
    let kept = parts.clone();
    let mut request = Request::from_request(laravel::axum::http::Request::from_parts(parts, body), &()).await?;
    request.extensions_mut().insert(crate::page::KeptParts(kept.clone()));
    Ok((kept, request))
}

/// Someone who may enter the panel, with what surrounds every page they see.
struct Visit<U> {
    user: Arc<U>,
    lang: String,
    look: shell::Look,
    /// The addresses of the resources the user may see.
    resources: Vec<String>,
    /// The addresses of the application's pages the user may open.
    pages: Vec<String>,
    notices: Vec<Notice>,
    /// The batches of queued jobs the user follows; none for a request that draws no menu.
    followed: Vec<crate::progress::Followed>,
    /// The menu's badges, by address; none for a request that draws no menu.
    badges: BTreeMap<String, Value>,
    /// The application's own entries of the menus; none for a request that draws no menu.
    items: crate::menu::Items,
    /// How many of the notices kept for the user aren't read; 0 for a request that draws no menu.
    unread: u64,
}

impl<U> Visit<U> {
    /// What the table at `url` needs to be read and drawn for this user, its links leading to its
    /// own address.
    fn table_context<'a>(
        &'a self,
        state: &'a State,
        url: &'a str,
        plural: &'a str,
        columns: &'a Choices,
    ) -> ViewContext<'a> {
        ViewContext {
            lang: &self.lang,
            i18n: &state.0.i18n,
            now: laravel::now().timestamp(),
            zone: &state.0.timezone,
            url,
            here: url,
            plural,
            columns,
            debounce: state.0.debounce,
            panel: &state.0,
            visible: &self.resources,
            opens_with_view: false,
        }
    }
}

impl<U> Visit<U> {
    /// The panel's resources and those this user sees.
    fn seen<'a>(&'a self, state: &'a State) -> crate::resource::Seen<'a> {
        crate::resource::Seen {
            resources: &state.0.resources,
            visible: &self.resources,
        }
    }
}

impl<U: PanelUser> Visit<U> {
    fn visitor(&self) -> Visitor<'_, U> {
        Visitor {
            lang: &self.lang,
            look: self.look,
            user: Some(self.user.as_ref()),
            resources: &self.resources,
            pages: &self.pages,
            notices: &self.notices,
            followed: &self.followed,
            badges: &self.badges,
            items: &self.items,
            unread: self.unread,
        }
    }
}

/// The signed-in user who may enter the panel, or the response that sends everyone else away: a
/// guest to the sign-in page (remembering where they were going), anyone else to a 403.
async fn enter<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    request: &Request,
) -> laravel::Result<Result<Visit<U>, Response>> {
    // A piece of a page that HTMX asked for doesn't draw the menu. The whole page, as after an
    // action, goes into the body, which the request names; so does the one the back button brings.
    let draws_menu = request.header("hx-request") != Some("true")
        || request.header("hx-target") == Some("nv-body")
        || request.header("hx-history-restore-request") == Some("true");
    let visit = let_in(auth, state, request, draws_menu).await?;
    Ok(match visit {
        Ok(visit) => {
            let mut notices: Vec<Notice> = request.session()?.pull(NOTICES_KEY).unwrap_or_default();
            // One that follows a batch comes from its own cookie, with how far the batch is.
            notices.retain(|notice| notice.batch.is_none());
            settle_notices(&state.0, request, &mut notices).await?;
            let mut followed = if draws_menu {
                crate::progress::followed(request, &key_of(visit.user.as_ref())?).await
            } else {
                Vec::new()
            };
            let told = followed.iter_mut().map(crate::progress::Followed::notice_mut);
            settle_notices(&state.0, request, told).await?;
            Ok(Visit {
                notices,
                followed,
                ..visit
            })
        }
        Err(response) => Err(response),
    })
}

/// Settles the buttons of these notices that run an action on a record, as the record is now.
async fn settle_notices(
    settings: &crate::panel::Settings,
    request: &Request,
    notices: impl IntoIterator<Item = &mut Notice>,
) -> laravel::Result<()> {
    for notice in notices {
        if notice.actions.is_empty() {
            continue;
        }
        let mut buttons = Value::Array(std::mem::take(&mut notice.actions));
        refusal::settle_buttons(settings, request, &mut buttons).await?;
        if let Value::Array(buttons) = buttons {
            notice.actions = buttons;
        }
    }
    Ok(())
}

/// [`settle_notices`] for the notices sent with `Notice::send` so far, which the page shows.
async fn settle_sent(state: &State, request: &Request) -> laravel::Result<()> {
    let mut sent = crate::action::take_sent();
    if !sent.is_empty() {
        settle_notices(&state.0, request, &mut sent).await?;
        laravel::context::add_hidden(crate::action::SENT_KEY, sent);
    }
    Ok(())
}

/// Why `answer` refuses, in the user's language, when it says.
fn why(state: &State, lang: &str, answer: &Answer) -> Option<String> {
    refusal::reason(answer).map(|reason| state.0.i18n.get(lang, &reason, &[]))
}

/// The user's key, as a batch they follow names them.
fn key_of<U: PanelUser>(user: &U) -> laravel::Result<Value> {
    Ok(serde_json::to_value(user.auth_id())?)
}

/// [`enter`] for a request the page makes by itself, such as a live block's: what the session
/// keeps for the next request (notices, a form's errors and what was typed) waits for the one the
/// user makes, and no menu is worked out. The session is saved whole at the end of every request,
/// the last one winning, so the script also keeps such requests out of the way of those the user
/// sends (`live.js`).
async fn enter_quietly<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    request: &Request,
) -> laravel::Result<Result<Visit<U>, Response>> {
    request.session()?.reflash();
    let_in(auth, state, request, false).await
}

/// What [`enter`] and [`enter_quietly`] share: the visit without its notices, with the menu's
/// badges and entries when it `draws_menu`.
async fn let_in<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    request: &Request,
    draws_menu: bool,
) -> laravel::Result<Result<Visit<U>, Response>> {
    let Some(user) = auth.user().await? else {
        return Ok(Err(to_sign_in(state, request)?));
    };
    if !user.can_access_panel() {
        return Err(laravel::abort(403));
    }
    if let Some(verification) = &state.0.verification
        && !(verification.verified)(&user)
    {
        return Ok(Err(to_verify_email(state, request)));
    }
    let mut resources = Vec::new();
    for (slug, resource) in &state.0.resources {
        if resource.may_view(request).await? {
            resources.push(slug.clone());
        }
    }
    crate::progress::belongs_to(&key_of(&user)?);
    let user = Arc::new(user);
    let lang = shell::language(&state.0, request);
    // The visit's context, for what is asked about it beside a page, such as an action's or a
    // page's `allowed`.
    let query = form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .into_owned()
        .collect();
    let context = crate::page::ErasedPage::new(
        user.clone(),
        lang.clone(),
        query,
        (state.0.i18n.clone(), state.0.timezone.clone()),
    );
    let pages: Vec<String> = state
        .0
        .pages
        .iter()
        .filter(|(_, page)| page.lets_in(&context))
        .map(|(slug, _)| slug.clone())
        .collect();
    let (badges, items) = if draws_menu {
        (
            badges(state, &context, (&resources, &pages)).await?,
            crate::menu::Items::of(&state.0, &context).await?,
        )
    } else {
        (BTreeMap::new(), crate::menu::Items::NONE)
    };
    let unread = if draws_menu && state.0.bell {
        // The page is there without the number.
        crate::bell::unread(user.as_ref()).await.unwrap_or_else(|error| {
            tracing::error!("Navis: the bell can't read its notices: {error}. Their table is made by a migration with `navis::notices_table!();`");
            0
        })
    } else {
        0
    };
    context.remember(request);
    Ok(Ok(Visit {
        user,
        pages,
        lang,
        look: shell::look(&state.0, request),
        resources,
        notices: Vec::new(),
        followed: Vec::new(),
        badges,
        items,
        unread,
    }))
}

/// The badges the resources and pages the user sees put beside themselves in the menu, each
/// asked with the visit's context, `cx`.
async fn badges(
    state: &State,
    cx: &crate::page::ErasedPage,
    (resources, pages): (&[String], &[String]),
) -> laravel::Result<BTreeMap<String, Value>> {
    let mut badges = BTreeMap::new();
    for slug in resources {
        let Some(resource) = state.0.resources.get(slug) else {
            continue;
        };
        if !resource.info().in_menu {
            continue;
        }
        if let Some(badge) = resource.badge(cx).await? {
            badges.insert(format!("/{slug}"), badge.menu());
        }
    }
    for slug in pages {
        let Some(badge_of) = state.0.pages.get(slug).and_then(|page| page.badge) else {
            continue;
        };
        if let Some(badge) = badge_of(cx.clone()).await? {
            badges.insert(format!("/{slug}"), badge.menu());
        }
    }
    Ok(badges)
}

/// The header a request from a dialog or a drawer names the page of its own that what it shows
/// has, such as a record's form; the `hx-headers` of the dialog sets it.
const PAGE_HEADER: &str = "navis-page";

/// The same for a plain form in a dialog, which sends no header: the query parameter on its
/// address that names the dialog's own page.
const FROM_PARAM: &str = "from";

/// Sends a guest to the sign-in page, remembering the page to come back to after it: the page
/// asked for, or, for a request HTMX sent from a page, that page (not the form or the piece of
/// it the request was for). A request from a dialog or a drawer names the page of its own that
/// what it shows has (`Navis-Page`); that one, when it is the panel's, wins over the page behind.
/// A form the browser sends itself comes back to the page it was on, by the `Referer`, when that
/// is a page of the panel on this site.
fn to_sign_in(state: &State, request: &Request) -> laravel::Result<Response> {
    let login = state.0.url("/login");
    let htmx = request.header("hx-request") == Some("true");
    let boosted = request.header("hx-boosted") == Some("true");
    let next = if request.method() == Method::GET && (!htmx || boosted) {
        Some(local_part(&request.full_url()).to_owned())
    } else if htmx {
        request
            .header(PAGE_HEADER)
            .filter(|page| inside_panel(page, &state.0.path))
            .or_else(|| request.header("hx-current-url").map(local_part))
            .map(str::to_owned)
    } else {
        // A form in a dialog names the dialog's own page in `from`, as the page it was sent
        // from is the table behind the dialog; any other form comes back to its page.
        let from = request
            .uri()
            .query()
            .and_then(|query| form_urlencoded::parse(query.as_bytes()).find(|(name, _)| name == FROM_PARAM))
            .map(|(_, page)| page.into_owned());
        let origin = request.origin();
        let referer = request
            .header("referer")
            .and_then(|referer| referer.strip_prefix(origin.as_str()))
            .map(str::to_owned);
        from.into_iter()
            .chain(referer)
            .find(|local| inside_panel(local, &state.0.path))
    };
    if let Some(next) = next {
        request.session()?.put(NEXT_KEY, next);
    }
    if !htmx {
        return Ok(Redirect::to(login).into_response());
    }
    // HTMX would follow a redirect inside the request and put the sign-in page into this one;
    // `HX-Redirect` has it load the sign-in page whole instead.
    Ok(().into_response().with_header("HX-Redirect", login))
}

/// The resource at `slug` when the visitor may see it: a 404 when there is none, a 403 when they
/// may not.
fn resource_of<'a, U>(state: &'a State, visit: &Visit<U>, slug: &str) -> laravel::Result<&'a Arc<dyn AnyResource>> {
    let Some(resource) = state.0.resources.get(slug) else {
        return Err(laravel::abort(404));
    };
    if !visit.resources.iter().any(|visible| visible == slug) {
        return Err(laravel::abort(403));
    }
    Ok(resource)
}

/// Who reads the panel's pages: their language and the panel's clock.
fn reader<'a, U>(state: &'a State, visit: &'a Visit<U>) -> Reader<'a> {
    Reader {
        i18n: &state.0.i18n,
        lang: &visit.lang,
        zone: &state.0.timezone,
        panel: &state.0,
        visible: &visit.resources,
        sent: None,
        tied: None,
    }
}

/// JSON for a response header, such as htmx's: a header holds printable ASCII only, so every
/// other character, a control character such as DEL included, is written as a JSON escape
/// (`"Створено"` as `"\u0421\u0442…"`), which reads back as the same text.
pub(crate) fn header_json(value: &Value) -> String {
    let mut out = String::new();
    for ch in value.to_string().chars() {
        if ch.is_ascii() && !ch.is_ascii_control() {
            out.push(ch);
        } else {
            let mut units = [0; 2];
            for unit in ch.encode_utf16(&mut units) {
                out.push_str(&format!("\\u{unit:04x}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn header_json_keeps_to_ascii_and_reads_back() {
        let value = serde_json::json!({ "title": "Створено 🚢" });
        let header = super::header_json(&value);
        assert!(header.is_ascii(), "{header}");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&header).unwrap(), value);
    }

    #[test]
    fn header_json_escapes_control_characters() {
        let value = serde_json::json!({ "title": "Acme\u{7f}\u{1}\t\u{1f}\u{85}\u{9f}" });
        let header = super::header_json(&value);
        assert!(
            header.bytes().all(|byte| byte == b' ' || byte.is_ascii_graphic()),
            "{header}"
        );
        assert!(header.contains("\\u007f"), "{header}");
        assert!(laravel::http::HeaderValue::from_str(&header).is_ok(), "{header}");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&header).unwrap(), value);
    }
}

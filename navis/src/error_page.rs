//! The panel's own error pages. The framework draws an error's page itself, with its style
//! written in the page; under the panel's path Navis draws it instead, with `error.html`, in the
//! panel's look and language, with the request's nonce, so the strict policy holds for it too.

use std::collections::BTreeMap;
use std::sync::Arc;

use laravel::Error;
use laravel::http::middleware::TokenMismatch;
use laravel::http::{IntoResponse, Request, Response, StatusCode};
use laravel::view::{Html, view};
use serde_json::json;

use crate::csp::Policy;
use crate::menu::Items;
use crate::panel::Settings;
use crate::routes::WrongList;
use crate::shell::{self, Page, Visitor};
use crate::user::PanelUser;

/// The error's answer drawn again by Navis, for a page of the panel that a browser asked for.
/// Everything else passes as it is: answers outside the panel, JSON, redirects, invalid input
/// (422), and in debug a failure's page with what went wrong, whose style and script carry the
/// request's nonce.
pub(crate) fn respond<U: PanelUser>(
    settings: &Settings,
    policy: &Arc<Policy>,
    response: Response,
    error: &Error,
    request: &Request,
) -> Response {
    let lang = shell::language(settings, request);
    let text = |key: &str| settings.i18n.get(&lang, key, &[]);
    // Why the user may not, as the policy says: for the script, which shows it in a notice, and
    // for the page.
    let refused = crate::refusal::reason_of(error).map(text);
    let response = match &refused {
        Some(reason) => response.with_header(crate::refusal::HEADER, crate::routes::header_json(&json!(reason))),
        None => response,
    };
    let wrong_list = error.is::<WrongList>();
    // The script shows a 422 as the form sent back; this one has no form, so it is a notice.
    if wrong_list && request.header("hx-request") == Some("true") {
        let mut notice = shell::Notice::new(crate::Color::Warning, text(WrongList::TITLE));
        notice.body = Some(text(WrongList::BODY));
        let shown = json!({ "navis:notify": { "notifications": [notice.view(0)] } });
        return StatusCode::UNPROCESSABLE_ENTITY
            .into_response()
            .with_header("HX-Reswap", "none")
            .with_header("HX-Trigger", crate::routes::header_json(&shown));
    }
    let status = response.status();
    let in_panel = request.path() == settings.path || request.path().starts_with(&format!("{}/", settings.path));
    let html = response
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("text/html"));
    let debug_failure = status.is_server_error() && laravel::config().app.debug;
    let invalid = status == StatusCode::UNPROCESSABLE_ENTITY && !wrong_list;
    if !in_panel || !html || status.as_u16() < 400 || invalid || debug_failure {
        return response;
    }

    // An error raised before the panel's own middleware, such as a stale form's, has no
    // nonce yet: give it one, and the policy, here.
    let nonce = match laravel::view::csp_nonce() {
        Some(_) => None,
        None => {
            let nonce = laravel::str::random(32);
            laravel::view::use_csp_nonce(&nonce);
            Some(nonce)
        }
    };

    if status == StatusCode::TOO_MANY_REQUESTS
        && request.path() == settings.url("/login")
        && let Some(page) = signing_in_later::<U>(settings, &response, request, &lang)
    {
        return finish(page, &response, nonce, policy);
    }
    // A form sent with a token its session doesn't hold: the framework answers 403, like a
    // refusal, but the page says the form went stale.
    let expired = error.is::<TokenMismatch>();
    let (icon, heading, description) = match status.as_u16() {
        _ if expired => (
            "clock-exclamation-point",
            text("This page has expired"),
            text(
                "It was open for a long time, or you signed in again in another tab. Go back to the page and send it once more.",
            ),
        ),
        403 => match refused {
            Some(reason) => ("shield-x", text("You may not do this"), reason),
            None => (
                "shield-x",
                text("No access"),
                text("Your account cannot open this page."),
            ),
        },
        422 => ("list-restart", text(WrongList::TITLE), text(WrongList::BODY)),
        404 => (
            "compass",
            text("Page not found"),
            text("The address may be mistyped, or the page has moved."),
        ),
        _ => (
            "server-crash",
            text("Something went wrong"),
            text("The page could not be loaded. Try again in a moment."),
        ),
    };
    let visitor = Visitor::<U> {
        lang: &lang,
        look: shell::look(settings, request),
        user: None,
        resources: &[],
        pages: &[],
        notices: &[],
        followed: &[],
        badges: &BTreeMap::new(),
        items: &Items::default(),
    };
    let page = Page {
        title: heading.clone(),
        current: "",
    };
    let mut data = shell::context(settings, &visitor, &page);
    // An error raised before the session started, such as one from a route outside the `web`
    // group, has no CSRF token to put in the page.
    data["no_session"] = json!(laravel::session::csrf_token().is_err());
    data["status"] = json!(status.as_u16());
    data["expired"] = json!(expired);
    data["heading"] = json!(heading);
    data["description"] = json!(description);
    data["error_icon"] = json!(icon);
    // Who is signed in isn't known here; the dashboard sends a guest on to sign in.
    data["action"] = json!({ "label": text("Back to the dashboard"), "url": settings.url("/"), "icon": "house" });

    let page = match view("navis::error", data).render() {
        Ok(page) => page,
        Err(error) => {
            tracing::error!(%error, "Navis: the error page couldn't be rendered");
            return response;
        }
    };
    finish(page, &response, nonce, policy)
}

/// The sign-in page again for an address that tried too often, saying how long to wait, from
/// the answer's `Retry-After`; `None` when it can't be drawn.
fn signing_in_later<U: PanelUser>(
    settings: &Settings,
    response: &Response,
    request: &Request,
    lang: &str,
) -> Option<Html> {
    let seconds = response
        .headers()
        .get("retry-after")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.trim().parse::<i64>().ok())
        .unwrap_or(60)
        .max(1);
    let visitor = Visitor::<U> {
        lang,
        look: shell::look(settings, request),
        user: None,
        resources: &[],
        pages: &[],
        notices: &[],
        followed: &[],
        badges: &BTreeMap::new(),
        items: &Items::default(),
    };
    let page = Page {
        title: settings.i18n.get(lang, "Please sign in", &[]),
        current: "/login",
    };
    let mut data = shell::context(settings, &visitor, &page);
    data["throttled"] = json!(settings.i18n.choice(
        lang,
        "Too many attempts. Try again in :count second.|Too many attempts. Try again in :count seconds.",
        seconds,
        &[]
    ));
    match view("navis::auth.login", data).render() {
        Ok(page) => Some(page),
        Err(error) => {
            tracing::error!(%error, "Navis: the sign-in page couldn't be rendered");
            None
        }
    }
}

/// `page` as the answer, with the error's status and headers, and the policy when the nonce is
/// new.
fn finish(page: Html, response: &Response, nonce: Option<String>, policy: &Policy) -> Response {
    let status = response.status();
    let mut drawn = (status, page).into_response();
    // What the error added to its answer, such as `Retry-After`, stays.
    for name in response.headers().keys() {
        if name == "content-type" || name == "content-length" || drawn.headers().contains_key(name) {
            continue;
        }
        for value in response.headers().get_all(name) {
            drawn.headers_mut().append(name.clone(), value.clone());
        }
    }
    match nonce {
        Some(nonce) => drawn.with_header("content-security-policy", policy.header(&nonce)),
        None => drawn,
    }
}

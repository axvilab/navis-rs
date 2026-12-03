//! The panel's own pages: signing in and out, the language, the dashboard.

use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::http::Method;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::Value;

use crate::panel::State;
use crate::shell::{self, LANGUAGE_KEY, NEXT_KEY, Page};
use crate::table::list::{ListParams, ListState, ViewContext};
use crate::user::PanelUser;

/// The signed-in user who may enter the panel, or the response that sends everyone else away: a
/// guest to the sign-in page (remembering where they were going), anyone else to a 403.
async fn enter<U: PanelUser>(auth: &Auth<U>, state: &State, request: &Request) -> laravel::Result<Result<U, Response>> {
    let Some(user) = auth.user().await? else {
        if request.method() == Method::GET {
            request.session()?.put(NEXT_KEY, local_part(&request.full_url()));
        }
        return Ok(Err(Redirect::to(format!("{}/login", state.0.path)).into_response()));
    };
    if !user.can_access_panel() {
        return Err(laravel::abort(403));
    }
    Ok(Ok(user))
}

/// `GET {panel}/`: the dashboard.
pub(crate) async fn dashboard<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    let user = match enter(&auth, &state, &request).await? {
        Ok(user) => user,
        Err(response) => return Ok(response),
    };
    let lang = shell::language(&state.0, &request);
    let title = state.0.i18n.get(&lang, "dashboard-title", &[]);
    let mut data = shell::context(&state.0, &lang, Some(&user), &Page { title, current: "/" });
    data["widgets"] = Value::Array(Vec::new());
    data["dashboard_columns"] = Value::from(2);
    Ok(view("navis::dashboard", data).into_response())
}

/// `GET {panel}/{resource}`: a resource's table, in the state the address asks for.
pub(crate) async fn list<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(slug): Params<String>,
    Query(params): Query<ListParams>,
    request: Request,
) -> laravel::Result<Response> {
    let user = match enter(&auth, &state, &request).await? {
        Ok(user) => user,
        Err(response) => return Ok(response),
    };
    let Some(resource) = state.0.resources.get(&slug) else {
        return Err(laravel::abort(404));
    };
    let info = resource.info();
    let lang = shell::language(&state.0, &request);
    let url = format!("{}/{}", state.0.path, info.slug);
    let cx = ViewContext {
        lang: &lang,
        i18n: &state.0.i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        url: &url,
        plural: &info.plural,
    };
    let table = resource.list(&ListState::parse(&params), &cx).await?;

    let current = format!("/{}", info.slug);
    let page = Page {
        title: info.plural.clone(),
        current: &current,
    };
    let mut data = shell::context(&state.0, &lang, Some(&user), &page);
    data["table"] = serde_json::to_value(table)?;
    data["list_url"] = Value::from(url);
    data["slug"] = Value::from(info.slug.as_str());
    Ok(view("navis::resources.list", data).into_response())
}

/// `GET {panel}/login`: the sign-in form. Someone already signed in goes to the dashboard.
pub(crate) async fn show_login<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    if auth.user().await?.is_some_and(|user| user.can_access_panel()) {
        return Ok(Redirect::to(format!("{}/", state.0.path)).into_response());
    }
    let lang = shell::language(&state.0, &request);
    let title = state.0.i18n.get(&lang, "auth-heading", &[]);
    let page = Page {
        title,
        current: "/login",
    };
    Ok(view("navis::auth.login", shell::context::<U>(&state.0, &lang, None, &page)).into_response())
}

/// What the sign-in form sends.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct SignIn {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: Option<String>,
}

/// `POST {panel}/login`: signs in. Wrong credentials and users who may not enter the panel get the
/// same answer, so the form doesn't tell which accounts exist.
pub(crate) async fn login<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    input: ValidRequest<SignIn>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let user = match auth.validate(&form.email, &form.password).await? {
        Some(user) if user.can_access_panel() => user,
        _ => invalid!(email => "These credentials do not match our records."),
    };
    auth.login(&user).remember(form.remember.is_some()).await?;
    let home = format!("{}/", state.0.path);
    let next: Option<String> = request.session()?.pull(NEXT_KEY);
    // Only back into the panel: never to an address a link could have planted.
    let target = next.filter(|next| inside_panel(next, &state.0.path)).unwrap_or(home);
    Ok(Redirect::to(target).into_response())
}

/// The path and query of the address `url`, without its scheme and host.
fn local_part(url: &str) -> &str {
    match url.split_once("://") {
        Some((_, rest)) => rest.find('/').map_or("/", |at| &rest[at..]),
        None => url,
    }
}

/// Whether `local`, a path with an optional query, is a page of the panel at `path`.
fn inside_panel(local: &str, path: &str) -> bool {
    !local.contains("://")
        && !local.starts_with("//")
        && (local == path || local.starts_with(&format!("{path}/")) || local.starts_with(&format!("{path}?")))
}

/// `POST {panel}/logout`: signs out and shows the sign-in page.
pub(crate) async fn logout<U: PanelUser>(auth: Auth<U>, state: Inject<State>) -> laravel::Result<Redirect> {
    auth.logout().await?;
    Ok(Redirect::to(format!("{}/login", state.0.path)))
}

/// What the language buttons in the user menu send.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct PickLanguage {
    #[validate(required, max_length(16))]
    lang: String,
}

/// `POST {panel}/language`: remembers the language for this session.
pub(crate) async fn language(state: Inject<State>, input: ValidRequest<PickLanguage>) -> laravel::Result<Redirect> {
    let (form, request) = input.into_parts();
    if let Some(code) = state.0.i18n.enabled(&form.lang) {
        request.session()?.put(LANGUAGE_KEY, code);
    }
    Ok(Redirect::back())
}

#[cfg(test)]
mod tests {
    use super::{inside_panel, local_part};

    #[test]
    fn only_panel_pages_are_followed_after_sign_in() {
        assert_eq!(
            local_part("http://localhost/admin/products?page=2"),
            "/admin/products?page=2"
        );
        assert_eq!(local_part("http://localhost"), "/");
        assert!(inside_panel("/admin/products?page=2", "/admin"));
        assert!(inside_panel("/admin", "/admin"));
        assert!(!inside_panel("/administrator", "/admin"));
        assert!(!inside_panel("/", "/admin"));
        assert!(!inside_panel("https://evil.example/admin/x", "/admin"));
        assert!(!inside_panel("//evil.example/admin", "/admin"));
    }
}

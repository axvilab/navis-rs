//! The panel's own pages: signing in and out, the language, the dashboard.

use std::sync::Arc;

use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::http::Method;
use laravel::prelude::*;
use laravel::validation::{ValidRequest, invalid};
use serde_json::Value;

use crate::panel::State;
use crate::resource::AnyResource;
use crate::shell::{self, LANGUAGE_KEY, NEXT_KEY, NOTICES_KEY, Notice, Page, Tone, Visitor};
use crate::table::list::{ListParams, ListState, ViewContext};
use crate::user::PanelUser;

/// Someone who may enter the panel, with what surrounds every page they see.
struct Visit<U> {
    user: U,
    lang: String,
    /// The addresses of the resources the user may see.
    resources: Vec<String>,
    notices: Vec<Notice>,
}

impl<U: PanelUser> Visit<U> {
    fn visitor(&self) -> Visitor<'_, U> {
        Visitor {
            lang: &self.lang,
            user: Some(&self.user),
            resources: &self.resources,
            notices: &self.notices,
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
    let Some(user) = auth.user().await? else {
        if request.method() == Method::GET {
            request.session()?.put(NEXT_KEY, local_part(&request.full_url()));
        }
        return Ok(Err(Redirect::to(format!("{}/login", state.0.path)).into_response()));
    };
    if !user.can_access_panel() {
        return Err(laravel::abort(403));
    }
    let mut resources = Vec::new();
    for (slug, resource) in &state.0.resources {
        if resource.may_view(request).await? {
            resources.push(slug.clone());
        }
    }
    Ok(Ok(Visit {
        user,
        lang: shell::language(&state.0, request),
        resources,
        notices: request.session()?.pull(NOTICES_KEY).unwrap_or_default(),
    }))
}

/// `GET {panel}/`: the dashboard.
pub(crate) async fn dashboard<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let title = state.0.i18n.get(&visit.lang, "dashboard-title", &[]);
    let mut data = shell::context(&state.0, &visit.visitor(), &Page { title, current: "/" });
    data["widgets"] = Value::Array(Vec::new());
    data["dashboard_columns"] = Value::from(2);
    Ok(view("navis::dashboard", data).into_response())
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

/// `GET {panel}/{resource}`: a resource's table, in the state the address asks for.
pub(crate) async fn list<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(slug): Params<String>,
    Query(params): Query<ListParams>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let info = resource.info();
    let url = format!("{}/{}", state.0.path, info.slug);
    let cx = ViewContext {
        lang: &visit.lang,
        i18n: &state.0.i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &url,
        plural: &info.plural,
    };
    let table = resource.list(&request, &ListState::parse(&params), &cx).await?;

    let current = format!("/{}", info.slug);
    let page = Page {
        title: info.plural.clone(),
        current: &current,
    };
    let mut data = shell::context(&state.0, &visit.visitor(), &page);
    data["table"] = serde_json::to_value(table)?;
    data["list_url"] = Value::from(url);
    data["slug"] = Value::from(info.slug.as_str());
    data["plural_lower"] = Value::from(info.plural.to_lowercase());
    data["singular_lower"] = Value::from(info.label.to_lowercase());
    if resource.may_create(&request).await? {
        data["header_action"] = serde_json::json!({
            "label": state.0.i18n.get(&visit.lang, "form-new", &[("label", info.label.to_lowercase().into())]),
            "url": format!("{}/create", data["list_url"].as_str().unwrap_or_default()),
            "icon": "plus",
        });
    }
    Ok(view("navis::resources.list", data).into_response())
}

/// The page with a resource's form: `fields` filled for a new record or an existing one.
fn form_page<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    sections: Vec<crate::form::SectionView>,
    key: Option<&str>,
) -> laravel::Result<Response> {
    let info = resource.info();
    let table = format!("{}/{}", state.0.path, info.slug);
    let label = info.label.to_lowercase();
    let (message, action) = match key {
        Some(key) => ("form-edit-title", format!("{table}/{key}")),
        None => ("form-create-title", table.clone()),
    };
    let title = state.0.i18n.get(
        &visit.lang,
        message,
        &[("label", label.clone().into()), ("title", label.into())],
    );
    let current = format!("/{}", info.slug);
    let mut data = shell::context(
        &state.0,
        &visit.visitor(),
        &Page {
            title,
            current: &current,
        },
    );
    data["breadcrumbs"] = serde_json::json!([
        { "label": info.plural, "url": table },
        { "label": data["title"], "url": null },
    ]);
    data["back"] = serde_json::json!({ "label": info.plural, "url": table });
    data["sections"] = serde_json::to_value(sections)?;
    data["action"] = Value::from(action);
    data["cancel_url"] = Value::from(table);
    data["editing"] = Value::from(key.is_some());
    Ok(view("navis::resources.form", data).into_response())
}

/// `GET {panel}/{resource}/create`: the form for a new record.
pub(crate) async fn create<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(slug): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    if !resource.has_form() {
        return Err(laravel::abort(404));
    }
    if !resource.may_create(&request).await? {
        return Err(laravel::abort(403));
    }
    form_page(&state, &visit, resource.as_ref(), resource.new_form().await?, None)
}

/// `POST {panel}/{resource}`: creates a record from the form.
pub(crate) async fn store<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(slug): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    resource.store(&request).await?;
    saved(&state, &visit, resource.as_ref(), &request, "form-created")
}

/// `GET {panel}/{resource}/{key}/edit`: the form for a record.
pub(crate) async fn edit<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let Some(fields) = resource.edit_form(&request, &key).await? else {
        return Err(laravel::abort(404));
    };
    form_page(&state, &visit, resource.as_ref(), fields, Some(&key))
}

/// `POST {panel}/{resource}/{key}`: saves a record from the form.
pub(crate) async fn update<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    if !resource.update(&request, &key).await? {
        return Err(laravel::abort(404));
    }
    saved(&state, &visit, resource.as_ref(), &request, "form-saved")
}

/// Back to the table, saying what was done.
fn saved<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    request: &Request,
    message: &str,
) -> laravel::Result<Response> {
    let notice = Notice::new(Tone::Success, state.0.i18n.get(&visit.lang, message, &[]));
    request.session()?.flash(NOTICES_KEY, vec![notice]);
    Ok(Redirect::to(format!("{}/{}", state.0.path, resource.info().slug)).into_response())
}

/// What a delete sends: the records, and the table to come back to.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct DeleteRecords {
    #[serde(default)]
    records: Vec<String>,
    #[serde(default)]
    back: Option<String>,
}

/// `POST {panel}/{resource}/delete`: deletes the records the user may delete, from a row's button
/// or from the selected rows, and goes back to the table.
pub(crate) async fn delete<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(slug): Params<String>,
    input: ValidRequest<DeleteRecords>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let done = resource.delete(&request, &form.records).await?;

    let text = |key: &str| state.0.i18n.get(&visit.lang, key, &[]);
    let mut notices = Vec::new();
    if done.deleted > 0 {
        notices.push(Notice::new(Tone::Success, text("form-deleted")));
    }
    if done.refused > 0 {
        #[allow(clippy::cast_precision_loss)] // a count of selected rows
        let count = done.refused as f64;
        notices.push(Notice::new(
            Tone::Warning,
            state
                .0
                .i18n
                .get(&visit.lang, "action-skipped", &[("count", count.into())]),
        ));
    }
    request.session()?.flash(NOTICES_KEY, notices);

    let table = format!("{}/{}", state.0.path, resource.info().slug);
    // Only back to this table: never to an address a form could have planted.
    let back = form.back.filter(|back| inside_panel(back, &table)).unwrap_or(table);
    Ok(Redirect::to(back).into_response())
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
    let visitor = Visitor::<U> {
        lang: &lang,
        user: None,
        resources: &[],
        notices: &[],
    };
    Ok(view("navis::auth.login", shell::context(&state.0, &visitor, &page)).into_response())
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

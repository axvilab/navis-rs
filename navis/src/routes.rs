//! The panel's own pages: signing in and out, the language, the dashboard.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use laravel::auth::Auth;
use laravel::axum::extract::FromRequest;
use laravel::axum::http::request::Parts;
use laravel::hash::Password;
use laravel::http::Method;
use laravel::prelude::*;
use laravel::time::civil;
use laravel::time::tz::TimeZone;
use laravel::validation::{InvalidInput, ValidRequest, ValidationError, invalid};
use laravel::view::View;
use serde_json::Value;

use crate::form::{self, AfterSave, Money, Place, SectionView, Shapes};
use crate::i18n::Reader;
use crate::panel::Density;
use crate::panel::State;
use crate::relation::RelatedLayout;
use crate::resource::{ActionInfo, ActionPage, AnyResource, FieldRan, Kind, Limits, ListBase, Ran, Saved};
use crate::shell::{
    self, DENSITY_COOKIE, LANGUAGE_KEY, NEXT_KEY, NOTICES_KEY, Notice, Page, THEME_COOKIE, Theme, Visitor,
};
use crate::table::Color;
use crate::table::columns::{self, Choices};
use crate::table::list::{ListParams, ListState, ViewContext};
use crate::user::PanelUser;
use laravel::cookie::Cookie;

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
    /// The menu's badges, by address; none for a request that draws no menu.
    badges: BTreeMap<String, Value>,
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
            badges: &self.badges,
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
        return Ok(Err(to_sign_in(state, request)?));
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
        .filter(|(_, page)| page.lets_in(&context, None))
        .map(|(slug, _)| slug.clone())
        .collect();
    context.remember(request);
    // A piece of a page that HTMX asked for doesn't draw the menu, so it needs no badges.
    let badges = if request.header("hx-request") == Some("true") {
        BTreeMap::new()
    } else {
        badges(state, request, &user, &lang, (&resources, &pages)).await?
    };
    Ok(Ok(Visit {
        user,
        pages,
        lang,
        look: shell::look(&state.0, request),
        resources,
        notices: request.session()?.pull(NOTICES_KEY).unwrap_or_default(),
        badges,
    }))
}

/// The badges the resources and pages the user sees put beside themselves in the menu.
async fn badges<U: PanelUser>(
    state: &State,
    request: &Request,
    user: &Arc<U>,
    lang: &str,
    (resources, pages): (&[String], &[String]),
) -> laravel::Result<BTreeMap<String, Value>> {
    let query: Vec<(String, String)> = form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .into_owned()
        .collect();
    let erased: Arc<dyn std::any::Any + Send + Sync> = user.clone();
    let mut badges = BTreeMap::new();
    for slug in resources {
        let Some(resource) = state.0.resources.get(slug) else {
            continue;
        };
        let seed = crate::resource::ScreenSeed {
            user: erased.clone(),
            record: None,
            lang: lang.to_owned(),
            query: query.clone(),
            i18n: state.0.i18n.clone(),
            zone: state.0.timezone.clone(),
        };
        if let Some(badge) = resource.badge(seed).await? {
            badges.insert(format!("/{slug}"), badge.menu());
        }
    }
    for slug in pages {
        let Some(badge_of) = state.0.pages.get(slug).and_then(|page| page.badge) else {
            continue;
        };
        let cx = crate::page::ErasedPage::new(
            erased.clone(),
            lang.to_owned(),
            query.clone(),
            (state.0.i18n.clone(), state.0.timezone.clone()),
        );
        if let Some(badge) = badge_of(cx).await? {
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

/// The resource's own blocks on screen `which` drawn into the page's places: its header, above,
/// below and beside its content. Nothing when it has none, or the screen is in a dialog.
async fn place_blocks<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    (which, record): (crate::screen::Which, Option<&crate::resource::Record>),
    request: &Request,
    data: &mut Value,
) -> laravel::Result<()> {
    let user: Arc<dyn std::any::Any + Send + Sync> = visit.user.clone();
    let seed = crate::resource::ScreenSeed {
        user,
        record,
        lang: visit.lang.clone(),
        query: form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
            .into_owned()
            .collect(),
        i18n: state.0.i18n.clone(),
        zone: state.0.timezone.clone(),
    };
    let Some(placed) = resource.screen(which, seed).await? else {
        return Ok(());
    };
    let names = crate::i18n::Names {
        i18n: &state.0.i18n,
        lang: &visit.lang,
    };
    let html = |blocks: &[crate::block::Block]| -> laravel::Result<String> {
        if blocks.is_empty() {
            return Ok(String::new());
        }
        let mut nodes = serde_json::to_value(blocks)?;
        crate::block::translate_captions(&mut nodes, &names);
        Ok(view("navis::partials.blocks", serde_json::json!({ "nodes": nodes }))
            .render()?
            .into_string())
    };
    data["screen"] = serde_json::json!({
        "above": html(&placed.above)?,
        "below": html(&placed.below)?,
        "aside": html(&placed.aside)?,
        "aside_width": placed.aside_width,
    });
    if !placed.header.is_empty() {
        data["slots"]["page_actions"] = Value::from(html(&placed.header)?);
    }
    Ok(())
}

/// `GET {panel}/{page}`: one of the application's own pages, built of blocks.
async fn own_page<U: PanelUser>(
    state: &State,
    visit: Visit<U>,
    slug: &str,
    page: &crate::page::PageRegistration,
    (parts, request): (Parts, &Request),
) -> laravel::Result<Response> {
    if !visit.pages.iter().any(|seen| seen == slug) {
        return Err(laravel::abort(403));
    }
    page_of_blocks(
        state,
        visit,
        &format!("/{slug}"),
        page,
        (None, Value::Null),
        serde_json::json!({}),
        (parts, request),
    )
    .await
}

/// `GET {panel}/{resource}/{page}` and `GET {panel}/{resource}/{key}/{page}`: a page the
/// application wrote for a resource, or for one of its records, under the resource's breadcrumbs.
async fn resource_page<U: PanelUser>(
    state: &State,
    visit: Visit<U>,
    resource: &dyn AnyResource,
    page: &crate::page::PageRegistration,
    key: Option<&str>,
    (parts, request): (Parts, &Request),
) -> laravel::Result<Response> {
    let info = resource.info();
    let table = state.0.url(&format!("/{}", info.slug));
    let mut crumbs = vec![serde_json::json!({ "label": info.plural(&state.0.i18n, &visit.lang), "url": table })];
    let mut title = String::new();
    let record = match key {
        Some(key) => {
            let Some((record, record_title)) = resource.record_for_page(request, key).await? else {
                return Err(laravel::abort(404));
            };
            title = record_title;
            let url = resource.view_place().map(|_| {
                state
                    .0
                    .url(&format!("/{}/{}", info.slug, crate::table::list::encode_segment(key)))
            });
            crumbs.push(serde_json::json!({ "label": &title, "url": url }));
            Some(record)
        }
        None => None,
    };
    let context = crate::page::ErasedPage::current(request)?;
    if !page.lets_in(&context, record.as_deref().map(|record| record as &dyn std::any::Any)) {
        return Err(laravel::abort(403));
    }
    let current = format!("/{}", info.slug);
    let mut head = serde_json::json!({});
    if let (Some(key), Some(record)) = (key, &record) {
        // The record's header, as on its own page, with the page's own actions after it.
        let (back, listed) = opened_from(state, resource, key, back_param(request).as_deref(), request);
        let path = format!(
            "/{}/{}/{}",
            info.slug,
            crate::table::list::encode_segment(key),
            page.slug
        );
        let here = if listed {
            format!("{}?back={}", state.0.url(&path), crate::table::list::encode(&back))
        } else {
            state.0.url(&path)
        };
        let header = HeaderOf {
            key,
            title: &title,
            record,
            rights: resource.record_rights(request, record).await?,
            limits: None,
        };
        record_header(
            state,
            &visit,
            request,
            resource,
            header,
            false,
            (&back, &here),
            &mut head,
        )
        .await?;
        if listed {
            let page_of = |other: &str| {
                Some(state.0.url(&format!(
                    "/{}/{}/{}",
                    info.slug,
                    crate::table::list::encode_segment(other),
                    page.slug
                )))
            };
            let walk = Walk {
                key,
                back: &back,
                open_in: Place::Page,
                page_of: &page_of,
            };
            head["neighbours"] = neighbours(state, &visit, request, resource, walk).await?;
        }
        head["back_url"] = Value::from(back.clone());
        head["record_tabs"] = record_tabs(
            state,
            &visit,
            resource,
            key,
            request,
            (page.slug, listed.then_some(back.as_str())),
        )
        .await?;
    }
    page_of_blocks(
        state,
        visit,
        &current,
        page,
        (record, Value::Array(crumbs)),
        head,
        (parts, request),
    )
    .await
}

/// The `back` of the request's own query: the table a record's page was opened from.
fn back_param(request: &Request) -> Option<String> {
    form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .find(|(name, _)| name == "back")
        .map(|(_, value)| value.into_owned())
}

/// A page of blocks the application wrote, in the panel's layout: `current` is the address the
/// menu marks, `about` the record it is about and the breadcrumbs above its own name, `head` what
/// the page of a record shows of it besides: its header and its tabs.
async fn page_of_blocks<U: PanelUser>(
    state: &State,
    visit: Visit<U>,
    current: &str,
    page: &crate::page::PageRegistration,
    about: (Option<crate::resource::Record>, Value),
    head: Value,
    (mut parts, request): (Parts, &Request),
) -> laravel::Result<Response> {
    let (record, crumbs) = about;
    let label = state.0.i18n.get(&visit.lang, page.label, &[]);
    let mut data = shell::context(&state.0, &visit.visitor(), &Page { title: label, current });
    let query = form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .into_owned()
        .collect();
    let lang = visit.lang.clone();
    let mut context = crate::page::ErasedPage::new(
        visit.user,
        visit.lang,
        query,
        (state.0.i18n.clone(), state.0.timezone.clone()),
    );
    if let Some(record) = record {
        context = context.about(record);
    }
    parts.extensions.insert(context);
    let mut built = (page.render)(parts).await?;
    let names = crate::i18n::Names {
        i18n: &state.0.i18n,
        lang: &lang,
    };
    let action = request.path().to_owned();
    // What was wrong with what a form of the page sent, and which form sent it: each form shows
    // its own.
    let session = request.session()?;
    let flashed = crate::block::Flashed {
        errors: session.get::<Value>("errors"),
        sent: session.old::<String>("_form"),
    };
    let labels = crate::block::Block::draw_forms(
        &mut built.blocks,
        &action,
        &names,
        &state.0.timezone,
        state.0.form_columns.count(),
        &flashed,
    );
    // What was wrong with what the page's form sent, said of each field by its label, in the
    // reader's language, in place of the framework's English the session flashed.
    if !labels.is_empty()
        && let Some(flashed) = flashed.errors
    {
        let forms = crate::i18n::relabel_flashed(flashed, &labels, &state.0.i18n, &lang);
        data["errors"] = forms.get("default").cloned().unwrap_or_else(|| serde_json::json!({}));
        data["form_errors"] = forms;
    }
    // The page's captions, as the developer wrote them in English, in the reader's language.
    let title = names.text(&built.title);
    data["title"] = Value::from(title.clone());
    data["heading"] = Value::from(title.clone());
    if let Value::Object(head) = head {
        for (name, value) in head {
            data[name] = value;
        }
    }
    if let Value::Array(mut crumbs) = crumbs {
        let back = crumbs.last().cloned().unwrap_or(Value::Null);
        crumbs.push(serde_json::json!({ "label": title, "url": null }));
        data["breadcrumbs"] = Value::Array(crumbs);
        data["back"] = back;
    }
    data["subheading"] = built
        .description
        .as_deref()
        .map_or(Value::Null, |description| Value::from(names.text(description)));
    let mut blocks = serde_json::to_value(&built.blocks)?;
    crate::block::translate_captions(&mut blocks, &names);
    data["blocks"] = blocks;
    data["header_widgets"] = Value::Array(Vec::new());
    data["footer_widgets"] = Value::Array(Vec::new());
    if !built.actions.is_empty() {
        let mut actions = serde_json::to_value(&built.actions)?;
        crate::block::translate_captions(&mut actions, &names);
        let actions = view("navis::partials.blocks", serde_json::json!({ "nodes": actions }))
            .render()?
            .into_string();
        data["slots"]["page_actions"] = Value::from(actions);
    }
    if let Some(width) = built.width {
        data["content_width"] = width
            .css(["64rem", "72rem", "80rem", "100%"])
            .map_or(Value::Null, Value::from);
    }
    Ok(view("navis::own-page", data).into_response())
}

/// The tabs of a record whose resource has pages of a record the application wrote: its own
/// page, as "Overview", and those pages the user may open, `current` marked; `null` without such
/// pages. Its form is the header's Edit button, not a tab. Opened from the table, `back`, each
/// tab still leads back to it and walks it.
async fn record_tabs<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    key: &str,
    request: &Request,
    (current, back): (&str, Option<&str>),
) -> laravel::Result<Value> {
    let info = resource.info();
    let pages: Vec<_> = state
        .0
        .resource_pages
        .iter()
        .filter(|((owner, _), page)| *owner == info.slug && page.record.is_some())
        .map(|(_, page)| *page)
        .collect();
    if pages.is_empty() {
        return Ok(Value::Null);
    }
    let Some((record, _)) = resource.record_for_page(request, key).await? else {
        return Ok(Value::Null);
    };
    let base = format!("/{}/{}", info.slug, crate::table::list::encode_segment(key));
    let text = |text: &str| state.0.i18n.get(&visit.lang, text, &[]);
    let address = |path: String| match back {
        Some(back) => format!("{}?back={}", state.0.url(&path), crate::table::list::encode(back)),
        None => state.0.url(&path),
    };
    let tab = |label: String, path: String, name: &str| serde_json::json!({ "label": label, "url": address(path), "active": name == current });
    let mut tabs = Vec::new();
    // Editing is the header's button, not a part of the record.
    if resource.view_place().is_some() {
        tabs.push(tab(text("Overview"), base.clone(), "view"));
    }
    let context = crate::page::ErasedPage::current(request)?;
    let record: &dyn std::any::Any = record.as_ref();
    for page in pages {
        if page.lets_in(&context, Some(record)) {
            tabs.push(tab(text(page.label), format!("{base}/{}", page.slug), page.slug));
        }
    }
    Ok(Value::Array(tabs))
}

/// `GET {panel}/{resource}/{key}/{page}`: a page the application wrote for one record.
pub(crate) async fn record_page<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, name)): Params<(String, String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let Some(page) = state
        .0
        .resource_pages
        .get(&(slug.clone(), name))
        .filter(|page| page.record.is_some())
    else {
        return Err(laravel::abort(404));
    };
    resource_page(&state, visit, resource.as_ref(), page, Some(&key), (parts, &request)).await
}

/// What a page's form sent, given to the page's `submit`, then back to the page with its notice,
/// or where the answer leads. A page without a `submit` takes nothing but what its forms with a
/// handler send.
async fn page_submit<U: PanelUser>(
    state: &State,
    visit: Visit<U>,
    page: &crate::page::PageRegistration,
    record: Option<crate::resource::Record>,
    sent: (Parts, &Request),
) -> laravel::Result<Response> {
    page_form_submit(state, visit, page, (record, None), sent).await
}

/// Which of a page's forms sent the request: the `_form` of a form with a handler.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct SentForm {
    #[serde(default, rename = "_form")]
    form: Option<String>,
}

/// What a page's form sent, given to its handler: the page's function runs again to build its
/// forms, and the form the request names takes it. A form without a handler sends to the page's
/// `submit`. Then back to the page with its notice, or where the answer leads. `records` is the
/// record of a record's page, read twice: for the page's function and for the form's handler.
async fn page_form_submit<U: PanelUser>(
    state: &State,
    visit: Visit<U>,
    page: &crate::page::PageRegistration,
    records: (Option<crate::resource::Record>, Option<crate::resource::Record>),
    (mut parts, request): (Parts, &Request),
) -> laravel::Result<Response> {
    let query = form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .into_owned()
        .collect();
    let context = crate::page::ErasedPage::new(
        visit.user.clone(),
        visit.lang.clone(),
        query,
        (state.0.i18n.clone(), state.0.timezone.clone()),
    );
    let about = |context: crate::page::ErasedPage, record: Option<crate::resource::Record>| match record {
        Some(record) => context.about(record),
        None => context,
    };
    let (record, again) = records;
    let done = match request.validate::<SentForm>().await?.form {
        Some(name) => {
            let mut built_from = parts.clone();
            built_from.extensions.insert(about(context.clone(), again));
            let built = (page.render)(built_from).await?;
            let Some(run) = crate::block::Block::form_run(&built.blocks, &name) else {
                return Err(laravel::abort(404));
            };
            parts.extensions.insert(about(context, record));
            run(parts, request).await?
        }
        None => {
            let Some(submit) = page.submit else {
                return Err(laravel::abort(405));
            };
            parts.extensions.insert(about(context, record));
            submit(parts, request).await?
        }
    };
    let notices = done
        .notice
        .iter()
        .map(|notice| shown_notice(state, &visit.lang, notice))
        .collect();
    let next = done.redirect.unwrap_or_else(|| request.path().to_owned());
    back_with(&state.0, request, notices, next)
}

/// The record a page of a resource is about, allowed for the user, or why not.
async fn page_record(
    resource: &dyn AnyResource,
    page: &crate::page::PageRegistration,
    key: Option<&str>,
    request: &Request,
) -> laravel::Result<Option<crate::resource::Record>> {
    let record = match key {
        Some(key) => match resource.record_for_page(request, key).await? {
            Some((record, _)) => Some(record),
            None => return Err(laravel::abort(404)),
        },
        None => None,
    };
    let context = crate::page::ErasedPage::current(request)?;
    if !page.lets_in(&context, record.as_deref().map(|record| record as &dyn std::any::Any)) {
        return Err(laravel::abort(403));
    }
    Ok(record)
}

/// `POST {panel}/{resource}/{key}/{page}`: what a record's page's form sent.
pub(crate) async fn record_page_submit<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, name)): Params<(String, String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let Some(page) = state
        .0
        .resource_pages
        .get(&(slug.clone(), name))
        .filter(|page| page.record.is_some())
    else {
        return Err(laravel::abort(404));
    };
    let record = page_record(resource.as_ref(), page, Some(&key), &request).await?;
    // A form with a handler is found by running the page's function again, which takes a
    // record of its own.
    let again = if request.validate::<SentForm>().await?.form.is_some() {
        page_record(resource.as_ref(), page, Some(&key), &request).await?
    } else {
        None
    };
    page_form_submit(&state, visit, page, (record, again), (parts, &request)).await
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
    let title = state.0.i18n.get(&visit.lang, "Dashboard", &[]);
    let mut data = shell::context(&state.0, &visit.visitor(), &Page { title, current: "/" });
    data["widgets"] = Value::Array(Vec::new());
    data["shortcuts"] = Value::Array(shortcuts(&state, &visit, &request).await?);
    data["dashboard_columns"] = Value::from(2);
    Ok(view("navis::dashboard", data).into_response())
}

/// The dashboard's shortcuts, while it has no widgets: each resource of the menu the user may
/// see, in the menu's order, with how many records they see (one count query each) and, when
/// they may create one, the address of its form.
async fn shortcuts<U>(state: &State, visit: &Visit<U>, request: &Request) -> laravel::Result<Vec<Value>> {
    let i18n = &state.0.i18n;
    // Ungrouped first, as in the menu.
    let mut groups: Vec<(Option<&str>, Vec<Value>)> = vec![(None, Vec::new())];
    for resource in state.0.resources.values() {
        let info = resource.info();
        if !info.in_menu || !visit.resources.contains(&info.slug) {
            continue;
        }
        let url = state.0.url(&format!("/{}", info.slug));
        let count = resource.count(request).await?;
        let create = match resource.may_create(request).await? {
            true => {
                serde_json::json!({ "url": format!("{url}/create"), "label": info.create_label(i18n, &visit.lang) })
            }
            false => Value::Null,
        };
        let shortcut = serde_json::json!({
            "label": info.plural(i18n, &visit.lang),
            "icon": info.icon.svg("nv-icon"),
            "url": url,
            "count": crate::format::Formats::new(&visit.lang).number(count as f64, 0),
            "create": create,
        });
        match groups.iter_mut().find(|(group, _)| *group == info.group) {
            Some((_, shortcuts)) => shortcuts.push(shortcut),
            None => groups.push((info.group, vec![shortcut])),
        }
    }
    Ok(groups.into_iter().flat_map(|(_, shortcuts)| shortcuts).collect())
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

/// `GET {panel}/components`: every component, for checking the look. Debug builds only.
pub(crate) async fn gallery<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let page = Page {
        title: "Components".into(),
        current: "/components",
    };
    Ok(view("navis::gallery", shell::context(&state.0, &visit.visitor(), &page)).into_response())
}

/// `GET {panel}/{resource}`: a resource's table, in the state the address asks for.
pub(crate) async fn list<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(slug): Params<String>,
    Query(params): Query<ListParams>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    if let Some(page) = state.0.pages.get(&slug) {
        return own_page(&state, visit, &slug, page, (parts, &request)).await;
    }
    let resource = resource_of(&state, &visit, &slug)?;
    let info = resource.info();
    let (label, plural) = (
        info.label(&state.0.i18n, &visit.lang),
        info.plural(&state.0.i18n, &visit.lang),
    );
    let url = state.0.url(&format!("/{}", info.slug));
    let choices = Choices::parse(request.cookie(&columns::cookie_name(&info.slug)).as_deref());
    let cx = ViewContext {
        lang: &visit.lang,
        i18n: &state.0.i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &url,
        here: &url,
        plural: &plural,
        columns: &choices,
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
    let table = resource
        .list(&request, &ListState::parse(&params, request.uri().query()), &cx)
        .await?;

    let current = format!("/{}", info.slug);
    let page = Page {
        title: plural.clone(),
        current: &current,
    };
    let mut data = shell::context(&state.0, &visit.visitor(), &page);
    data["table"] = serde_json::to_value(table)?;
    crate::table::list::place_row_actions(&mut data["table"]);
    data["list_url"] = Value::from(url);
    data["columns_url"] = Value::from(state.0.url(&format!("/columns/{}", info.slug)));
    data["slug"] = Value::from(info.slug.as_str());
    data["plural_lower"] = Value::from(plural.to_lowercase());
    data["singular_lower"] = Value::from(label.to_lowercase());
    data["edit_in"] = Value::from(resource.place(true).as_str());
    data["view_in"] = Value::from(view_place(&state, resource.as_ref()).as_str());
    if resource.may_create(&request).await? {
        let url = format!("{}/create", data["list_url"].as_str().unwrap_or_default());
        // A form that opens in a dialog is fetched into the overlay; the link still leads to
        // the form's page without the script.
        let attrs = match resource.place(false) {
            Place::Page => serde_json::json!({}),
            Place::Modal | Place::Drawer => serde_json::json!({
                "hx-get": url,
                "hx-target": "#nv-overlay",
                "hx-swap": "innerHTML",
                "hx-push-url": "false",
            }),
        };
        data["header_action"] = serde_json::json!({
            "label": info.create_label(&state.0.i18n, &visit.lang),
            "url": url,
            "icon": "plus",
            "attrs": attrs,
        });
    }
    // The address the table is shown at, as the table writes it: a filter's form sends a range
    // as two fields, which the address bar shouldn't keep.
    let here = data["table"]["here_url"].as_str().unwrap_or_default().to_owned();
    place_blocks(
        &state,
        &visit,
        resource.as_ref(),
        (crate::screen::Which::List, None),
        &request,
        &mut data,
    )
    .await?;
    let response = view("navis::resources.list", data).into_response();
    if request.header("hx-request") == Some("true") && !here.is_empty() && !fetches_options(&request) {
        return Ok(response.with_header("HX-Push-Url", here));
    }
    Ok(response)
}

/// Whether the script fetches a list only for the records one of its filters offers, as the
/// filter's form opens: the address bar stays as it is.
fn fetches_options(request: &Request) -> bool {
    request.header(crate::resource::OPTIONS_HEADER).is_some()
}

/// `GET {panel}/{resource}/export`: the table at the state the address asks for, as CSV, for
/// whoever may see the table, when it offers that.
pub(crate) async fn export<U: PanelUser>(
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
    let plural = info.plural(&state.0.i18n, &visit.lang);
    let url = state.0.url(&format!("/{}", info.slug));
    let choices = Choices::parse(request.cookie(&columns::cookie_name(&info.slug)).as_deref());
    let cx = ViewContext {
        lang: &visit.lang,
        i18n: &state.0.i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &url,
        here: &url,
        plural: &plural,
        columns: &choices,
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
    let list = ListState::parse(&params, request.uri().query());
    match resource.export(&request, &list, &cx).await? {
        Some(download) => Ok(download.into_response()),
        None => Err(laravel::abort(404)),
    }
}

/// Whether the request came from a form in a modal or a drawer: the script fetches the form into
/// the page's overlay and sends it from there.
fn from_dialog(request: &Request) -> bool {
    request.header("hx-request") == Some("true")
        && matches!(
            request.header("hx-target"),
            Some("nv-overlay" | "nv-dialog-form" | "nv-overlay-pick" | "nv-pick-form")
        )
}

/// Whether the script sent a form on its own page: one with a file field, so that a form sent
/// back with what is wrong keeps the files chosen. It wants the form alone back, or where to go.
fn from_page_script(request: &Request) -> bool {
    request.header("hx-request") == Some("true") && request.header("hx-target") == Some("nv-page-form")
}

/// The table to come back to after a form: the address in `back` when it is this resource's
/// table, with its search, sort and page; else the plain table.
fn back_to(state: &State, resource: &dyn AnyResource, back: Option<&str>) -> String {
    let table = state.0.url(&format!("/{}", resource.info().slug));
    back.map(local_part)
        .filter(|local| {
            *local == table
                || local.starts_with(&format!("{table}?"))
                || is_view_page(&table, local)
                || lists_here(state, resource, local)
        })
        .map_or(table, str::to_owned)
}

/// Whether `local` is the own page of one of the records of the table at `table`, which its
/// form goes back to when opened from there.
fn is_view_page(table: &str, local: &str) -> bool {
    let Some(rest) = local.strip_prefix(&format!("{table}/")) else {
        return false;
    };
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    !path.is_empty() && !path.contains('/') && !matches!(path, "create" | "export")
}

/// The key, as an address writes it, of the record whose edit page or own page `local` is, in
/// the table at `table`.
fn record_page_key<'a>(table: &str, local: &'a str) -> Option<&'a str> {
    let rest = local.strip_prefix(&format!("{table}/"))?;
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [key, "edit"] if !key.is_empty() => Some(key),
        [key] if !key.is_empty() && !matches!(*key, "create" | "export") => Some(key),
        _ => None,
    }
}

/// The key, as an address writes it, of the record whose edit page, own page or a page the
/// application wrote for it `local` is, in the table at `table`.
fn any_record_page_key<'a>(state: &State, table: &str, local: &'a str) -> Option<&'a str> {
    record_page_key(table, local).or_else(|| written_record_page_key(state, table, local))
}

/// The key, as an address writes it, of the record whose page the application wrote `local` is,
/// in the table at `table`: `/{resource}/{key}/{page}`.
fn written_record_page_key<'a>(state: &State, table: &str, local: &'a str) -> Option<&'a str> {
    let rest = local.strip_prefix(&format!("{table}/"))?;
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    let slug = table.rsplit('/').next()?;
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [key, page] if !key.is_empty() => state
            .0
            .resource_pages
            .get(&(slug.to_owned(), (*page).to_owned()))
            .filter(|page| page.record.is_some())
            .map(|_| *key),
        _ => None,
    }
}

/// The address in the `back` of `local`'s own query: the table a record's page was opened from.
fn back_of(local: &str) -> Option<String> {
    let query = local.split_once('?')?.1;
    let query = query.split('#').next().unwrap_or(query);
    form_urlencoded::parse(query.as_bytes())
        .find(|(name, _)| name == "back")
        .map(|(_, value)| value.into_owned())
}

/// Whether the panel's page at `local` shows a related list of `resource`'s records: another
/// resource's edit page, or the list's own page.
fn lists_here(state: &State, resource: &dyn AnyResource, local: &str) -> bool {
    let Some(rest) = local.strip_prefix(&state.0.url("/")) else {
        return false;
    };
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    let model = resource.info().model;
    let lists = |slug: &str, relation: Option<&str>| {
        state.0.resources.get(slug).is_some_and(|parent| {
            parent
                .lists()
                .iter()
                .any(|list| list.related == model && relation.is_none_or(|name| name == list.relation))
        })
    };
    match path.split('/').collect::<Vec<_>>().as_slice() {
        [slug, _, "edit"] => lists(slug, None),
        ["related", slug, _, relation] => lists(slug, Some(relation)),
        [slug, key] => !matches!(*key, "create" | "export") && lists(slug, None),
        _ => false,
    }
}

/// The address of the related list `relation` of the record with this key of the resource at
/// `slug`: the list's own page.
fn related_url(state: &State, slug: &str, key: &str, relation: &str) -> String {
    state.0.url(&format!(
        "/related/{slug}/{}/{relation}",
        crate::table::list::encode_segment(key)
    ))
}

/// The address of the own page of the record with this key of the resource at `slug`; none
/// for a key its page can't have (see [`crate::table::list::view_url`]).
fn view_url(state: &State, slug: &str, key: &str) -> Option<String> {
    crate::table::list::view_url(&state.0.url(&format!("/{slug}")), key)
}

/// The address of the form of the record with this key of the resource at `slug`.
fn edit_url(state: &State, slug: &str, key: &str) -> String {
    state
        .0
        .url(&format!("/{slug}/{}/edit", crate::table::list::encode_segment(key)))
}

/// Where the records of `resource` open on their own page: as the resource says; else, when it
/// has no cards or related lists, which a dialog leaves out, in the kind of dialog its form edits
/// them in; else as the panel does.
fn view_place(state: &State, resource: &dyn AnyResource) -> Place {
    if let Some(place) = resource.view_place().flatten() {
        return place;
    }
    match resource.place(true) {
        Place::Page => state.0.view_in,
        dialog if resource.lists().is_empty() => dialog,
        _ => state.0.view_in,
    }
}

/// What opens a form: a link to its page, which the script fetches into the overlay when the
/// form opens in a dialog.
fn opener(url: &str, place: Place) -> Value {
    match place {
        Place::Page => serde_json::json!({}),
        Place::Modal | Place::Drawer => serde_json::json!({
            "hx-get": url,
            "hx-target": "#nv-overlay",
            "hx-swap": "innerHTML",
            "hx-push-url": "false",
        }),
    }
}

/// Which related list to draw, of which record, and where.
struct RelatedAt<'a> {
    /// The resource of the record whose list it is.
    parent: &'a dyn AnyResource,
    /// The record's key.
    key: &'a str,
    base: ListBase,
    /// What the address asks of the list: search, sort, filters, page.
    list_state: &'a ListState,
    /// Drawn on the record's form rather than on the list's own page.
    embedded: bool,
    /// Where its rows' actions and forms come back to.
    back: &'a str,
    /// The record picked to link, without the script: the list's own page shows it ready.
    picked: Option<&'a str>,
    /// The user may change the record, so the list may add records to it.
    editable: bool,
}

/// A related list of a record, as its section draws it; `None` when the user doesn't see the
/// related resource.
async fn related_view<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    at: RelatedAt<'_>,
) -> laravel::Result<Option<Value>> {
    let RelatedAt {
        parent,
        key,
        base,
        list_state,
        embedded,
        back,
        picked,
        editable,
    } = at;
    let Ok(Some(child)) = crate::resource::of_model(&state.0.resources, base.list.related) else {
        return Ok(None);
    };
    let info = child.info();
    if !visit.resources.contains(&info.slug) {
        return Ok(None);
    }
    let i18n = &state.0.i18n;
    let parent_slug = &parent.info().slug;
    let relation = base.list.relation;
    let url = state.0.url(&format!("/{}", info.slug));
    let here = related_url(state, parent_slug, key, relation);
    let plural = info.plural(i18n, &visit.lang);
    let choices = Choices::parse(request.cookie(&columns::cookie_name(&info.slug)).as_deref());
    let cx = ViewContext {
        lang: &visit.lang,
        i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &url,
        here: &here,
        plural: &plural,
        columns: &choices,
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
    let limits = Limits {
        edit: base.list.edit,
        delete: base.list.delete,
        one: false,
    };
    let links = base.links.clone();
    let table = child
        .related_list(request, base.query, base.left_out, limits, list_state, &cx)
        .await?;
    let mut table = serde_json::to_value(table)?;
    crate::table::list::place_row_actions(&mut table);
    // A list that takes editing or deleting away says so to the pages its rows open.
    if base.list.withheld.edit || base.list.withheld.delete {
        let limits = RelationLimits {
            via: format!("{parent_slug}/{}/{relation}", crate::table::list::encode_segment(key)),
            edit: !base.list.withheld.edit,
            delete: !base.list.withheld.delete,
        };
        if let Some(rows) = table["rows"].as_array_mut() {
            for row in rows {
                for link in ["view_url", "edit_url"] {
                    if let Some(url) = row[link].as_str() {
                        row[link] = Value::from(with_via(url, Some(&limits)));
                    }
                }
            }
        }
    }
    // The related resource's own table downloads its records.
    table["export_url"] = Value::Null;
    let mut attach = Value::Null;
    if let Some(links) = links.as_ref().filter(|_| editable) {
        let shown = Linked {
            child: child.as_ref(),
            list: &base.list,
            links,
            here: &here,
            picked,
            parent_label: parent.info().label(i18n, &visit.lang),
        };
        attach = link_view(state, visit, request, shown, &mut table).await?;
    }
    let creates = editable
        && (base.fill.is_some() || (base.list.linked && base.list.create && links.is_some() && child.has_form()));
    let create = match creates {
        true if child.may_create(request).await? => {
            let mut query = form_urlencoded::Serializer::new(String::new());
            query.append_pair(
                "via",
                &format!("{parent_slug}/{}/{relation}", crate::table::list::encode_segment(key)),
            );
            query.append_pair("back", back);
            let address = format!("{url}/create?{}", query.finish());
            serde_json::json!({
                "label": info.create_label(i18n, &visit.lang),
                "attrs": opener(&address, child.place(false)),
                "url": address,
            })
        }
        _ => Value::Null,
    };
    Ok(Some(serde_json::json!({
        "id": format!("nv-related-{relation}"),
        "heading": i18n.get(&visit.lang, &crate::resource::words(relation), &[]),
        "url": here,
        "table": table,
        "slug": info.slug,
        "columns_url": state.0.url(&format!("/columns/{}", info.slug)),
        "edit_in": child.place(true).as_str(),
        "view_in": view_place(state, child.as_ref()).as_str(),
        "push_url": if embedded { "false" } else { "true" },
        "back": back,
        "create": create,
        "attach": attach,
    })))
}

/// The card of a record's one related record, as its template draws it: the values the
/// related resource's table shows (those the user keeps), the record's title, a link to its
/// page when the related resource's policy lets the user read it and one to its form when it
/// lets them change it. `None` when the user
/// doesn't see the related resource.
async fn card_view<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    base: ListBase,
) -> laravel::Result<Option<Value>> {
    let Ok(Some(child)) = crate::resource::of_model(&state.0.resources, base.list.related) else {
        return Ok(None);
    };
    let info = child.info();
    if !visit.resources.contains(&info.slug) {
        return Ok(None);
    }
    let i18n = &state.0.i18n;
    let url = state.0.url(&format!("/{}", info.slug));
    let plural = info.plural(i18n, &visit.lang);
    let choices = Choices::parse(request.cookie(&columns::cookie_name(&info.slug)).as_deref());
    let cx = ViewContext {
        lang: &visit.lang,
        i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &url,
        here: &url,
        plural: &plural,
        columns: &choices,
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
    let limits = Limits {
        edit: base.list.edit,
        delete: false,
        one: true,
    };
    let first = ListState::default();
    let table = child
        .related_list(request, base.query, base.left_out, limits, &first, &cx)
        .await?;
    let relation = base.list.relation;
    let heading = i18n.get(&visit.lang, &crate::resource::words(relation), &[]);
    let Some(row) = table.rows.first() else {
        return Ok(Some(serde_json::json!({
            "id": format!("nv-card-{relation}"),
            "heading": heading,
            "record": null,
        })));
    };
    let values: Vec<Value> = table
        .columns
        .iter()
        .zip(&row.cells)
        .filter(|(column, _)| !column.hidden)
        .map(|(column, cell)| serde_json::json!({ "label": column.label, "cell": cell }))
        .collect();
    let edit = (base.list.edit && row.editable).then(|| {
        serde_json::json!({
            "url": row.edit_url,
            "attrs": opener(&row.edit_url, child.place(true)),
        })
    });
    let view = row.view_url.as_ref().map(|url| {
        serde_json::json!({
            "url": url,
            "attrs": opener(url, view_place(state, child.as_ref())),
        })
    });
    // Its first value leads where a row's click does: the table's `row_url`, else the record's
    // page, else its form.
    let own = row
        .url
        .as_ref()
        .map(|url| serde_json::json!({ "url": url, "attrs": { "hx-boost": "false" } }));
    let link = own.or_else(|| view.clone()).or_else(|| edit.clone());
    Ok(Some(serde_json::json!({
        "id": format!("nv-card-{relation}"),
        "heading": heading,
        "record": {
            "title": row.title,
            "values": values,
            "view": view,
            "edit": edit,
            "link": link,
        },
    })))
}

/// A many-to-many's related list, as [`link_view`] draws what it adds.
struct Linked<'a> {
    /// The related resource.
    child: &'a dyn AnyResource,
    list: &'a crate::relation::ListSpec,
    links: &'a crate::resource::LinkOps,
    /// The list's own address, which its links' addresses are under.
    here: &'a str,
    /// The record picked to link without the script.
    picked: Option<&'a str>,
    /// What the list's record is, as the heading of the join row's columns.
    parent_label: String,
}

/// What a many-to-many's list adds to the related resource's table, `table`: "Detach" on each
/// row and for the selected rows, and a switch for each join row column it toggles. Returns how
/// it links records the user picks ("Attach"), when it does: those not linked yet, all of them
/// when few, else searched as the user types or on a page of their own.
async fn link_view<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    shown: Linked<'_>,
    table: &mut Value,
) -> laravel::Result<Value> {
    let Linked {
        child,
        list,
        links,
        here,
        picked,
        parent_label,
    } = shown;
    let i18n = &state.0.i18n;
    let lang = visit.lang.as_str();
    let text = |key: &str| i18n.get(lang, key, &[]);
    let rows = table["rows"].as_array().cloned().unwrap_or_default();
    if list.detach && !rows.is_empty() {
        let url = format!("{here}/detach");
        for row in table["rows"].as_array_mut().into_iter().flatten() {
            let title = row["title"].as_str().unwrap_or_default().to_owned();
            let detach = serde_json::json!({
                "url": url,
                "label": text("Detach"),
                "icon": "unlink",
                "color": "gray",
                "confirm": i18n.get(lang, "Detach :title from this record?", &[("title", title)]),
                "explain": Value::Null,
                "asks": false,
                "shown": Value::Null,
                "delete": false,
            });
            if let Some(actions) = row["actions"].as_array_mut() {
                actions.push(detach);
            }
            row["selectable"] = Value::Bool(true);
        }
        if let Some(bulk) = table["bulk_actions"].as_array_mut() {
            bulk.push(serde_json::json!({
                "url": url,
                "label": text("Detach"),
                "icon": "unlink",
                "color": "gray",
                "confirm": text("Detach the selected records from this record?"),
                "explain": Value::Null,
                "asks": false,
                "shown": Value::Null,
                "delete": false,
            }));
        }
        table["selectable"] = Value::Bool(true);
        table["has_actions"] = Value::Bool(true);
        // With "Detach" on every row, a row with an action of its own has two: they are placed
        // again.
        crate::table::list::place_row_actions(table);
    }
    if let (false, Some(joins)) = (list.toggles.is_empty(), &links.joins) {
        let keys: Vec<String> = rows
            .iter()
            .filter_map(|row| row["key"].as_str().map(str::to_owned))
            .collect();
        let values = if keys.is_empty() {
            Default::default()
        } else {
            joins(keys).await?
        };
        // Under a heading of their own: the record's, not the related record's columns.
        let names: Vec<String> = list
            .toggles
            .iter()
            .map(|toggle| format!("join_{}", toggle.column))
            .collect();
        let group = serde_json::json!({
            "key": "join",
            "heading": parent_label,
            "members": names.join(" "),
            "span": names.len(),
            "empty": false,
        });
        match table["groups"].as_array_mut() {
            Some(groups) => groups.push(group),
            None => {
                let span = table["columns"].as_array().map_or(0, Vec::len);
                let before =
                    serde_json::json!({ "key": "", "heading": null, "members": "", "span": span, "empty": true });
                table["groups"] = Value::Array(if span > 0 { vec![before, group] } else { vec![group] });
            }
        }
        for toggle in &list.toggles {
            let label = i18n.get(
                lang,
                ":column here",
                &[("column", i18n.get(lang, &crate::resource::words(toggle.column), &[]))],
            );
            let name = format!("join_{}", toggle.column);
            if let Some(columns) = table["columns"].as_array_mut() {
                columns.push(serde_json::json!({
                    "name": name,
                    "label": label,
                    "align": "center",
                    "sort_url": null,
                    "sorted": null,
                    "hidden": false,
                    "visible_from": null,
                    "style": null,
                    "cell_style": null,
                    "shrink": true,
                    "wrap": false,
                }));
            }
            for row in table["rows"].as_array_mut().into_iter().flatten() {
                let key = row["key"].as_str().unwrap_or_default().to_owned();
                let on = values
                    .get(&key)
                    .and_then(|join| join[toggle.column].as_bool())
                    .unwrap_or(false);
                let cell = serde_json::json!({
                    "name": name,
                    "field": toggle.column,
                    "align": "center",
                    "kind": "toggle",
                    "text": label,
                    "on": on,
                    "action": format!("{here}/link/{}", crate::table::list::encode_segment(&key)),
                    "color": null,
                    "icon": null,
                    "placeholder": false,
                    "copy": null,
                    "description": null,
                    "url": null,
                    "new_tab": false,
                    "tooltip": null,
                    "lead": null,
                });
                if let Some(cells) = row["cells"].as_array_mut() {
                    cells.push(cell);
                }
            }
        }
    }
    if !list.attach {
        return Ok(Value::Null);
    }
    let picker = form::Picker {
        related: list.related,
        narrowing: Some(links.unlinked.clone()),
        owner: None,
        title: None,
        creatable: false,
        editable: false,
        many: true,
    };
    let offering = child.offer(request, &picker, picked).await?;
    let remote = offering.all.is_none();
    let options: Vec<Value> = offering
        .all
        .unwrap_or_else(|| offering.current.into_iter().collect())
        .into_iter()
        .map(|record| serde_json::json!({ "value": record.key, "label": record.title }))
        .collect();
    if options.is_empty() && !remote {
        // Every record the user sees is linked already.
        return Ok(Value::Null);
    }
    let pick = format!("{here}/attach");
    let mut choose = form_urlencoded::Serializer::new(String::new());
    choose.append_pair("back", here);
    Ok(serde_json::json!({
        "url": pick,
        "label": text("Attach"),
        "placeholder": text("Find records to attach…"),
        "options": options,
        "picked": picked.map(|key| vec![key]).unwrap_or_default(),
        "remote": remote,
        "pick_url": pick,
        "choose": format!("{pick}?{}", choose.finish()),
        "chip_values": state.0.chip_values,
    }))
}

/// What the list template reads of a related list, as its own names: the list's table, where
/// its links lead, its ids, and where its actions come back to.
fn list_data(list: &Value) -> Value {
    serde_json::json!({
        "related": list,
        "table": list["table"],
        "list_url": list["url"],
        "slug": list["slug"],
        "columns_url": list["columns_url"],
        "edit_in": list["edit_in"],
        "view_in": list["view_in"],
        "list_id": list["id"],
        "push_url": list["push_url"],
        "back_here": list["back"],
    })
}

/// Whose related lists a form's page shows, and which list's tab the address opens.
struct Shown<'a> {
    parent: &'a dyn AnyResource,
    key: &'a str,
    open: Option<&'a str>,
    /// The record's page they are drawn on: its form or its own page.
    here: String,
    /// The user may change the record, so its lists may add records to it.
    editable: bool,
}

/// Whether a record's page shows these many related lists of `parent` as tabs.
fn as_tabs(state: &State, parent: &dyn AnyResource, lists: usize) -> bool {
    lists > 1 && parent.related_layout().unwrap_or(state.0.related_layout) == RelatedLayout::Tabs
}

/// The related lists under a record's form, at their first page: one after another, or as
/// tabs, of which only the open one's list is drawn; the others are fetched when opened, or,
/// without the script, their tab's link opens the page again with that tab open. Empty when the
/// user sees none of them.
async fn related_lists<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    shown: Shown<'_>,
    bases: Vec<ListBase>,
) -> laravel::Result<String> {
    let Shown {
        parent,
        key,
        open,
        here,
        editable,
    } = shown;
    let slug = &parent.info().slug;
    let first = ListState::default();
    let tabs = as_tabs(state, parent, bases.len());
    let seen = |base: &ListBase| {
        crate::resource::of_model(&state.0.resources, base.list.related)
            .ok()
            .flatten()
            .filter(|child| visit.resources.contains(&child.info().slug))
    };
    let bases: Vec<ListBase> = bases.into_iter().filter(|base| seen(base).is_some()).collect();
    if bases.is_empty() {
        return Ok(String::new());
    }
    let mut data = serde_json::json!({ "lang": visit.lang });
    if !tabs {
        let mut lists = Vec::new();
        for base in bases {
            let at = RelatedAt {
                parent,
                key,
                base,
                list_state: &first,
                embedded: true,
                back: &here,
                picked: None,
                editable,
            };
            if let Some(list) = related_view(state, visit, request, at).await? {
                lists.push(list_html(state, visit, &list)?);
            }
        }
        data["lists"] = Value::from(lists.join(""));
        return Ok(view("navis::resources._related-lists", data).render()?.into_string());
    }
    let opened = open
        .filter(|open| bases.iter().any(|base| base.list.relation == *open))
        .unwrap_or(bases[0].list.relation)
        .to_owned();
    let mut views = Vec::new();
    let mut active = String::new();
    for base in bases {
        let Some(child) = seen(&base) else { continue };
        let relation = base.list.relation;
        let url = format!("{here}?related={relation}");
        let is_open = relation == opened;
        let count = if is_open {
            let at = RelatedAt {
                parent,
                key,
                base,
                list_state: &first,
                embedded: true,
                back: &url,
                picked: None,
                editable,
            };
            let Some(list) = related_view(state, visit, request, at).await? else {
                continue;
            };
            let mut data = list_data(&list);
            data["lang"] = Value::from(visit.lang.clone());
            data["first_day"] = Value::from(shell::first_day(&state.0, &visit.lang));
            data["time_zone"] = Value::from(shell::time_zone(&state.0));
            active = view("navis::resources._list", data).render()?.into_string();
            // An empty list draws no pages.
            list["table"]["pagination"]["total"].as_u64().unwrap_or_default()
        } else {
            child.related_count(request, base.query).await?
        };
        views.push(serde_json::json!({
            "id": format!("nv-related-{relation}"),
            "heading": state.0.i18n.get(&visit.lang, &crate::resource::words(relation), &[]),
            "icon": child.info().icon.svg("nv-icon"),
            "count": count,
            "url": url,
            "src": related_url(state, slug, key, relation),
            "active": is_open,
        }));
    }
    data["tabs"] = Value::from(views);
    data["active"] = Value::from(active);
    Ok(view("navis::resources._related-lists", data).render()?.into_string())
}

/// A related list's section under a record's form, drawn on its own: the list template reads
/// its table under the names a resource's table page gives it.
fn list_html<U>(state: &State, visit: &Visit<U>, list: &Value) -> laravel::Result<String> {
    let mut data = list_data(list);
    data["lang"] = Value::from(visit.lang.clone());
    data["first_day"] = Value::from(shell::first_day(&state.0, &visit.lang));
    data["time_zone"] = Value::from(shell::time_zone(&state.0));
    Ok(view("navis::resources._related", data).render()?.into_string())
}

/// The related list of another record a form creates a record from, as `via` names it
/// (`customers/5/orders`): what ties the new record to that record, and the list's records.
/// A 404 when there is no such list of `child`'s records, or it doesn't create them; a 403 when
/// the user may not change that record.
async fn via_of<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    child: &dyn AnyResource,
    via: &str,
) -> laravel::Result<(ViaShown, Box<dyn std::any::Any + Send>)> {
    let [slug, key, relation] = via.split('/').collect::<Vec<_>>()[..] else {
        return Err(laravel::abort(404));
    };
    let key = form_urlencoded::parse(format!("k={key}").as_bytes())
        .next()
        .map(|(_, key)| key.into_owned())
        .unwrap_or_default();
    let parent = resource_of(state, visit, slug)?;
    let Some((lists, _, editable)) = parent.lists_of(request, &key, &state.0.resources).await? else {
        return Err(laravel::abort(404));
    };
    // A record joins another's list only where the user may change that one.
    if !editable {
        return Err(laravel::abort(403));
    }
    let found = lists
        .into_iter()
        .find(|base| base.list.relation == relation && base.list.related == child.info().model);
    let Some(ListBase {
        list,
        title,
        query,
        fill,
        links,
        ..
    }) = found
    else {
        return Err(laravel::abort(404));
    };
    // A has-many's list fills the key that ties a new record to the record; a many-to-many's
    // links it.
    let (foreign_key, value, attach) = match (fill, links) {
        (Some(fill), _) => (fill.foreign_key, fill.value, None),
        (None, Some(links)) if list.linked && list.create && child.has_form() => {
            ("", String::new(), Some(links.attach))
        }
        _ => return Err(laravel::abort(404)),
    };
    let shown = ViaShown {
        via: format!("{slug}/{}/{relation}", crate::table::list::encode_segment(&key)),
        foreign_key,
        value,
        title,
        back: edit_url(state, slug, &key),
        attach,
    };
    Ok((shown, query))
}

/// What a related list lets be done with its records, carried to the record's page, dialog and
/// form opened from it, and to what they send: `via` names the list (`customers/5/orders`).
#[derive(Clone)]
struct RelationLimits {
    via: String,
    edit: bool,
    delete: bool,
}

/// The limits of the related list `via` names (`customers/5/orders`), when it lists `child`'s
/// records and takes something away: `None` for no such list or one that takes nothing away.
async fn relation_limits<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    child: &dyn AnyResource,
    via: Option<&str>,
) -> laravel::Result<Option<RelationLimits>> {
    let Some([slug, key, relation]) = via
        .map(|via| via.split('/').collect::<Vec<_>>())
        .and_then(|parts| <[&str; 3]>::try_from(parts).ok())
    else {
        return Ok(None);
    };
    let key = form_urlencoded::parse(format!("k={key}").as_bytes())
        .next()
        .map(|(_, key)| key.into_owned())
        .unwrap_or_default();
    let parent = resource_of(state, visit, slug)?;
    let Some((lists, _, _)) = parent.lists_of(request, &key, &state.0.resources).await? else {
        return Ok(None);
    };
    let found = lists
        .into_iter()
        .find(|base| base.list.relation == relation && base.list.related == child.info().model);
    Ok(found
        .filter(|base| base.list.withheld.edit || base.list.withheld.delete)
        .map(|base| RelationLimits {
            via: format!("{slug}/{}/{relation}", crate::table::list::encode_segment(&key)),
            edit: !base.list.withheld.edit,
            delete: !base.list.withheld.delete,
        }))
}

/// The related list a request from a record's page, dialog or form names in `_via`, or, sent
/// from a related list's own row, its address in `back` (`/admin/related/customers/5/orders`).
fn sent_via(state: &State, via: Option<&str>, back: Option<&str>) -> Option<String> {
    if let Some(via) = via {
        return Some(via.to_owned());
    }
    let rest = local_part(back?).strip_prefix(&state.0.url("/related/"))?;
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    Some(path.to_owned())
}

/// What a record's form sent again, such as after a field's action, names of the related list
/// the form was opened from.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct ViaSent {
    #[serde(default, rename = "_via")]
    via: Option<String>,
}

/// A record's form drawn again, as opened from the related list its `_via` names: without
/// Delete when that list takes deleting away, and naming the list again.
async fn limit_form<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    resource: &dyn AnyResource,
    data: &mut Value,
) -> laravel::Result<()> {
    let sent: ViaSent = request.validate().await?;
    let Some(limits) = relation_limits(state, visit, request, resource, sent.via.as_deref()).await? else {
        return Ok(());
    };
    if !limits.delete
        && let Some(data) = data.as_object_mut()
    {
        data.remove("delete");
    }
    data["via"] = Value::from(limits.via);
    Ok(())
}

/// `url` with the related list it was opened from, when that list takes something away.
fn with_via(url: &str, limits: Option<&RelationLimits>) -> String {
    match limits {
        Some(limits) => {
            let join = if url.contains('?') { '&' } else { '?' };
            format!("{url}{join}via={}", crate::table::list::encode(&limits.via))
        }
        None => url.to_owned(),
    }
}

/// The related list a form creates a record from, as the form shows it.
#[derive(Clone)]
struct ViaShown {
    /// As the form sends it back.
    via: String,
    /// The new record's column that ties it to the list's record, and its value; none for a
    /// many-to-many's list.
    foreign_key: &'static str,
    value: String,
    /// What the list's record is called.
    title: String,
    /// The list's record's form.
    back: String,
    /// Links the new record to the list's record, for a many-to-many's list.
    attach: Option<crate::resource::KeysDo<()>>,
}

impl ViaShown {
    /// The form's field that ties the new record to the list's record, which the form shows
    /// and sends as it is: the record's title.
    fn lock(&self, sections: &mut [SectionView]) {
        let field = sections
            .iter_mut()
            .flat_map(|section| section.fields.iter_mut())
            .find(|field| field.name == self.foreign_key);
        if let Some(field) = field {
            field.value.clone_from(&self.value);
            field.control = "picker";
            field.options = Vec::new();
            field.picker = Some(form::PickerView {
                url: String::new(),
                choose: String::new(),
                remote: false,
                read_only: Some(self.title.clone()),
                create: None,
                edit: None,
            });
        }
    }
}

/// A many-to-many's related list of the record with this key of the resource at `slug`, and its
/// related resource, for whoever may change the record and sees the related resource: a 404
/// without the record or such a list, a 403 when the policy refuses or the user doesn't see the
/// related resource.
async fn linked_list<'a, U>(
    state: &'a State,
    visit: &Visit<U>,
    request: &Request,
    (slug, key, relation): (&str, &str, &str),
) -> laravel::Result<(ListBase, crate::resource::LinkOps, &'a Arc<dyn AnyResource>)> {
    let parent = resource_of(state, visit, slug)?;
    let Some((lists, _, editable)) = parent.lists_of(request, key, &state.0.resources).await? else {
        return Err(laravel::abort(404));
    };
    // Links change only where the user may change the record.
    if !editable {
        return Err(laravel::abort(403));
    }
    let Some(mut base) = lists
        .into_iter()
        .find(|base| base.list.relation == relation && base.list.linked)
    else {
        return Err(laravel::abort(404));
    };
    let Some(links) = base.links.take() else {
        return Err(laravel::abort(404));
    };
    let Ok(Some(child)) = crate::resource::of_model(&state.0.resources, base.list.related) else {
        return Err(laravel::abort(404));
    };
    if !visit.resources.contains(&child.info().slug) {
        return Err(laravel::abort(403));
    }
    Ok((base, links, child))
}

/// Where a change to a related list's links goes back to: the record's form or the list's own
/// page, as the form sent, else the record's form.
fn back_to_list(state: &State, (slug, key, relation): (&str, &str, &str), back: Option<&str>) -> String {
    let form = edit_url(state, slug, key);
    let list = related_url(state, slug, key, relation);
    back.map(local_part)
        .filter(|back| {
            let path = back.split(['?', '#']).next().unwrap_or(back);
            (path == form || path == list) && !back.contains("//")
        })
        .map_or(form, str::to_owned)
}

/// The related records a list's link changes name, and where to go back to.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct LinkSent {
    #[serde(default)]
    records: Vec<String>,
    #[serde(default)]
    back: Option<String>,
}

/// The related records named once each, at most as many as a bulk action takes.
fn named_once(mut keys: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    keys.retain(|key| !key.is_empty() && seen.insert(key.clone()));
    keys.truncate(1000);
    keys
}

/// `POST {panel}/related/{resource}/{key}/{relation}/attach`: links the records picked to the
/// record, all or none in one transaction. Every one must be a record the user sees and not
/// linked yet; otherwise nothing is linked and the list says so.
pub(crate) async fn attach<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation)): Params<(String, String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let names = (slug.as_str(), key.as_str(), relation.as_str());
    let (base, links, child) = linked_list(&state, &visit, &request, names).await?;
    if !base.list.attach {
        return Err(laravel::abort(404));
    }
    let sent: LinkSent = request.validate().await?;
    let back = back_to_list(&state, names, sent.back.as_deref());
    let keys = named_once(sent.records);
    if keys.is_empty() {
        return Ok(Redirect::to(back).into_response());
    }
    let picker = link_picker(&base, &links, false);
    let text = |key: &str| state.0.i18n.get(&visit.lang, key, &[]);
    let attached = laravel::db::transaction(async |_| {
        if !child.offers_all(&request, &picker, &keys).await? {
            return Ok(false);
        }
        (links.attach)(keys.clone()).await?;
        Ok(true)
    })
    .await?;
    let notice = if attached {
        Notice::new(Color::Success, text("Attached"))
    } else {
        Notice::new(
            Color::Warning,
            text("Nothing was attached: choose among the records offered."),
        )
    };
    back_with(&state.0, &request, vec![notice], back)
}

/// `POST {panel}/related/{resource}/{key}/{relation}/detach`: unlinks the selected records from
/// the record, in one transaction: only records the user sees.
pub(crate) async fn detach<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation)): Params<(String, String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let names = (slug.as_str(), key.as_str(), relation.as_str());
    let (base, links, child) = linked_list(&state, &visit, &request, names).await?;
    if !base.list.detach {
        return Err(laravel::abort(404));
    }
    let sent: LinkSent = request.validate().await?;
    let back = back_to_list(&state, names, sent.back.as_deref());
    let keys = named_once(sent.records);
    if keys.is_empty() {
        return Ok(Redirect::to(back).into_response());
    }
    let picker = link_picker(&base, &links, true);
    let text = |key: &str| state.0.i18n.get(&visit.lang, key, &[]);
    let detached = laravel::db::transaction(async |_| {
        if !child.offers_all(&request, &picker, &keys).await? {
            return Ok(false);
        }
        (links.detach)(keys.clone()).await?;
        Ok(true)
    })
    .await?;
    let notice = if detached {
        Notice::new(Color::Success, text("Detached"))
    } else {
        Notice::new(
            Color::Warning,
            text("Nothing was detached: choose among the list's records."),
        )
    };
    back_with(&state.0, &request, vec![notice], back)
}

/// `POST {panel}/related/{resource}/{key}/{relation}/link/{child}`: switches a column of the join
/// row that links the record `child` to the record, as the form sends it (`featured=1`), for a
/// column the list toggles and a record linked to it that the user sees.
pub(crate) async fn link<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation, related)): Params<(String, String, String, String)>,
    mut request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let names = (slug.as_str(), key.as_str(), relation.as_str());
    let (base, links, child) = linked_list(&state, &visit, &request, names).await?;
    let input = sent_values(&mut request).await?;
    let Some((toggle, on)) = base.list.toggles.iter().find_map(|toggle| {
        let sent = input.get(toggle.column)?;
        Some((toggle, matches!(sent.as_str(), Some("1" | "true" | "on"))))
    }) else {
        return Err(laravel::abort(422));
    };
    let back = back_to_list(&state, names, input.get("back").and_then(Value::as_str));
    let picker = link_picker(&base, &links, true);
    let keys = vec![related.clone()];
    let changed = laravel::db::transaction(async |_| {
        if !child.offers_all(&request, &picker, &keys).await? {
            return Ok(false);
        }
        (links.update)(related.clone(), (toggle.write)(on)).await?;
        Ok(true)
    })
    .await?;
    if !changed {
        return Err(laravel::abort(404));
    }
    back_with(&state.0, &request, Vec::new(), back)
}

/// What the page that picks records to link asks: words to search, a page.
#[laravel::query]
pub(crate) struct AttachQuery {
    search: Option<String>,
    page: Option<u64>,
}

/// `GET {panel}/related/{resource}/{key}/{relation}/attach`: a page of the records a
/// many-to-many's list may link, those the user sees and not linked yet, searched by the
/// related resource's search. A script gets the `<option>`s; without it a page whose records
/// lead back to the list's own page with the record picked, ready to link.
pub(crate) async fn attach_pick<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation)): Params<(String, String, String)>,
    Query(query): Query<AttachQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let names = (slug.as_str(), key.as_str(), relation.as_str());
    let (base, links, child) = linked_list(&state, &visit, &request, names).await?;
    if !base.list.attach {
        return Err(laravel::abort(404));
    }
    let picker = link_picker(&base, &links, false);
    let list = related_url(&state, &slug, &key, &relation);
    let i18n = &state.0.i18n;
    let parent = resource_of(&state, &visit, &slug)?;
    let page = PickPage {
        search: query.search.as_deref(),
        page: query.page,
        slug: &slug,
        action: format!("{list}/attach"),
        key: None,
        back: Some(&list),
        sent_as: "_attach".into(),
        create: None,
        heading: None,
        hint: i18n.get(&visit.lang, "Choose one to attach.", &[]),
        crumbs: vec![
            (
                parent.info().plural(i18n, &visit.lang),
                Some(state.0.url(&format!("/{slug}"))),
            ),
            (
                i18n.get(&visit.lang, &crate::resource::words(&relation), &[]),
                Some(list.clone()),
            ),
        ],
    };
    pick_answer(&state, &visit, &request, child.as_ref(), &picker, page).await
}

/// The records a many-to-many's list may change the links of: those linked to its record, or
/// those not linked yet.
fn link_picker(base: &ListBase, links: &crate::resource::LinkOps, linked: bool) -> form::Picker {
    form::Picker {
        related: base.list.related,
        narrowing: Some(if linked {
            links.linked.clone()
        } else {
            links.unlinked.clone()
        }),
        owner: None,
        title: None,
        creatable: false,
        editable: false,
        many: true,
    }
}

/// `GET {panel}/related/{resource}/{key}/{relation}`: a related list of a record, on a page of
/// its own, at the state the address asks for; what the list under the record's form links to,
/// and what its links fetch with the script. For whoever may change the record and see the
/// related resource.
pub(crate) async fn related<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation)): Params<(String, String, String)>,
    Query(params): Query<ListParams>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let parent = resource_of(&state, &visit, &slug)?;
    let Some((lists, viewable, editable)) = parent.lists_of(&request, &key, &state.0.resources).await? else {
        return Err(laravel::abort(404));
    };
    let shown = lists.iter().filter(|base| !base.list.card).count();
    let Some(base) = lists
        .into_iter()
        .find(|base| base.list.relation == relation && !base.list.card)
    else {
        return Err(laravel::abort(404));
    };
    // The record's page the list is under: the one that fetched it, else the record's own
    // page when the user may read it there, else its form.
    let edit = edit_url(&state, &slug, &key);
    let own = view_url(&state, &slug, &key).filter(|_| viewable);
    let current = request
        .header("hx-current-url")
        .map(local_part)
        .map(|current| current.split(['?', '#']).next().unwrap_or(current).to_owned());
    let fetched = request.header("hx-request") == Some("true");
    let page = match &current {
        Some(current) if fetched && (*current == edit || own.as_ref() == Some(current)) => current.clone(),
        _ => own.unwrap_or(edit),
    };
    // Fetched by the list under the record's page, which stays where it is.
    let embedded = fetched && current.as_ref() == Some(&page);
    // Under a page whose lists are tabs, what the list does comes back to its tab.
    let form = match as_tabs(&state, parent.as_ref(), shown) {
        true => format!("{page}?related={relation}"),
        false => page,
    };
    let here = related_url(&state, &slug, &key, &relation);
    let list_state = ListState::parse(&params, request.uri().query());
    let back = if embedded { form.clone() } else { list_state.url(&here) };
    let title = base.title.clone();
    // Without the script, the record picked on the page that picks one to link.
    let picked = form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
        .find(|(name, _)| name == "_attach")
        .map(|(_, key)| key.into_owned());
    let at = RelatedAt {
        parent: parent.as_ref(),
        key: &key,
        base,
        list_state: &list_state,
        embedded,
        back: &back,
        picked: picked.as_deref(),
        editable,
    };
    let Some(list) = related_view(&state, &visit, &request, at).await? else {
        return Err(laravel::abort(403));
    };
    let info = parent.info();
    let heading = list["heading"].as_str().unwrap_or_default().to_owned();
    let current = format!("/{}", info.slug);
    let page = Page {
        title: heading.clone(),
        current: &current,
    };
    let mut data = shell::context(&state.0, &visit.visitor(), &page);
    data["subheading"] = Value::from(title.clone());
    data["breadcrumbs"] = serde_json::json!([
        { "label": info.plural(&state.0.i18n, &visit.lang), "url": state.0.url(&current) },
        { "label": title, "url": form },
        { "label": heading, "url": null },
    ]);
    data["back"] = serde_json::json!({ "label": title, "url": form });
    let pushed = list["table"]["here_url"].as_str().unwrap_or_default().to_owned();
    if let (Some(data), Value::Object(own)) = (data.as_object_mut(), list_data(&list)) {
        data.extend(own);
    }
    let response = view("navis::resources.related", data).into_response();
    if request.header("hx-request") == Some("true") && !embedded && !pushed.is_empty() && !fetches_options(&request) {
        return Ok(response.with_header("HX-Push-Url", pushed));
    }
    Ok(response)
}

/// The address the user came to a form from: the page that fetched it, else the one that linked
/// to it.
fn came_from(request: &Request) -> Option<&str> {
    request.header("hx-current-url").or_else(|| request.header("referer"))
}

/// The record a form edits.
#[derive(Clone, Copy)]
struct Editing<'a> {
    key: &'a str,
    /// What the record is called, such as "Casey Customer".
    title: &'a str,
    /// Whether the user may delete it, so the form offers that too.
    deletable: bool,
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
    }
}

/// A resource's form for a new record, or for the one being edited: a page of its own, or a
/// dialog when the request came from one.
fn form_view<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    sections: Vec<SectionView>,
    editing: Option<Editing<'_>>,
    back: &str,
    dialog: bool,
) -> laravel::Result<View> {
    let (template, data) = form_data(state, visit, resource, sections, editing, back, dialog)?;
    Ok(view(template, data))
}

/// The template and data of [`form_view`].
fn form_data<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    sections: Vec<SectionView>,
    editing: Option<Editing<'_>>,
    back: &str,
    dialog: bool,
) -> laravel::Result<(&'static str, Value)> {
    let info = resource.info();
    let table = state.0.url(&format!("/{}", info.slug));
    let plural = info.plural(&state.0.i18n, &visit.lang);
    let (title, action) = match editing {
        Some(editing) => (
            state
                .0
                .i18n
                .get(&visit.lang, "Edit :title", &[("title", editing.title.to_owned())]),
            format!("{table}/{}", crate::table::list::encode_segment(editing.key)),
        ),
        None => (info.create_label(&state.0.i18n, &visit.lang), table.clone()),
    };
    let place = resource.place(editing.is_some());
    // The form's own page, which a dialog showing it names to the requests sent from it.
    let page = match editing {
        Some(_) => format!("{action}/edit"),
        None => format!("{table}/create"),
    };

    let mut data = if dialog {
        serde_json::json!({
            "lang": visit.lang,
            "title": title,
            // What the calendar beside a date field needs.
            "first_day": shell::first_day(&state.0, &visit.lang),
            "time_zone": shell::time_zone(&state.0),
            "form_columns": state.0.form_columns.count(),
            "chip_values": state.0.chip_values,
        })
    } else {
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
            { "label": plural, "url": table },
            { "label": data["title"], "url": null },
        ]);
        data["back"] = serde_json::json!({ "label": plural, "url": back });
        data
    };
    // A form with a file field sends the file too.
    let multipart = sections
        .iter()
        .flat_map(|section| &section.fields)
        .any(|field| matches!(field.control, "file" | "files"));
    data["multipart"] = Value::from(multipart);
    let mut form_blocks = serde_json::to_value(crate::block::form_blocks(&sections, state.0.form_columns.count()))?;
    let names = crate::i18n::Names {
        i18n: &state.0.i18n,
        lang: &visit.lang,
    };
    crate::block::translate_captions(&mut form_blocks, &names);
    data["form_blocks"] = form_blocks;
    data["sections"] = serde_json::to_value(sections)?;
    data["action"] = Value::from(action);
    data["back_url"] = Value::from(back);
    data["editing"] = Value::from(editing.is_some());
    data["in_dialog"] = Value::from(dialog);
    data["drawer"] = Value::from(place == Place::Drawer);
    data["page"] = Value::from(page);
    let (click_away, unsaved) = resource.form_guards();
    data["click_away"] = Value::from(click_away.unwrap_or(state.0.close_on_click_away));
    data["warn_unsaved"] = Value::from(unsaved.unwrap_or(state.0.warn_unsaved));
    data["create_another"] = Value::from(state.0.create_another && resource.creates_another());
    data["picking"] = Value::Null;
    data["via"] = Value::Null;
    if let Some(editing) = editing.filter(|editing| editing.deletable) {
        data["delete"] = serde_json::json!({
            "url": format!("{table}/actions/delete"),
            "key": editing.key,
            "question": state.0.i18n.get(&visit.lang, "Delete :title?", &[("title", editing.title.to_owned())]),
        });
    }
    let template = if dialog {
        "navis::resources.form-dialog"
    } else {
        "navis::resources.form"
    };
    Ok((template, data))
}

/// What the pick page of a filter asks: words to search, a page, and the table to go back to.
#[laravel::query]
pub(crate) struct PickFilterQuery {
    search: Option<String>,
    page: Option<u64>,
    back: Option<String>,
}

/// `GET {panel}/pick/{resource}/filters/{filter}`: a page of the records the table's filter by
/// records may pick, searched by the related resource's search, among those the user sees
/// there. A script gets the `<option>`s, and a header with the next page when there is one;
/// without the script it is a page whose records lead back to the table filtered by them, with
/// the records picked before.
///
/// Allowed when the user sees both the table's resource and the related one.
pub(crate) async fn pick_filter<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, filter)): Params<(String, String)>,
    Query(query): Query<PickFilterQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let Some((model, owner)) = resource.records_filter(&filter) else {
        return Err(laravel::abort(404));
    };
    let picker = form::Picker {
        related: model,
        narrowing: None,
        owner,
        title: None,
        creatable: false,
        editable: false,
        many: false,
    };
    let related = picked_resource(&state, &visit, &picker)?;

    // Without the script the records lead back to the table, which the page came from: the
    // resource's own, or a related list of its records on a page of its own.
    let table = state.0.url(&format!("/{slug}"));
    let related_list = state.0.url("/related/");
    let back = query.back.as_deref().map(local_part).filter(|back| {
        let own = *back == table || back.starts_with(&format!("{table}?"));
        let list = back.starts_with(&related_list) && lists_here(&state, resource.as_ref(), back);
        (own || list) && !back.contains("//")
    });
    let i18n = &state.0.i18n;
    let page = PickPage {
        search: query.search.as_deref(),
        page: query.page,
        slug: &slug,
        action: state.0.url(&format!("/pick/{slug}/filters/{filter}")),
        key: None,
        back,
        sent_as: filter.clone(),
        create: None,
        heading: None,
        hint: i18n.get(&visit.lang, "Choose one to filter the list by.", &[]),
        crumbs: vec![(
            resource.info().plural(i18n, &visit.lang),
            Some(back.map_or(table.clone(), str::to_owned)),
        )],
    };
    pick_answer(&state, &visit, &request, related.as_ref(), &picker, page).await
}

/// What a picker's address asks: words to search, a page, the record whose form it fills (none
/// for a new one), and the form to go back to with the pick.
#[laravel::query]
pub(crate) struct PickQuery {
    search: Option<String>,
    page: Option<u64>,
    key: Option<String>,
    back: Option<String>,
}

/// `GET {panel}/pick/{resource}/{field}`: a page of the records the form's field `field` may
/// pick, searched by the related resource's search, among those the user sees there and the
/// field offers. A script gets the `<option>`s, and a header with the next page when there is
/// one; without the script it is a page whose records lead back to the form with the pick.
///
/// Allowed when the user sees the related resource and may create a record of the form's
/// resource, or change the record `key` names.
pub(crate) async fn pick<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, field)): Params<(String, String)>,
    Query(query): Query<PickQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let Some(picker) = resource.picker(&field, state.0.pickers) else {
        return Err(laravel::abort(404));
    };
    let related = picked_resource(&state, &visit, &picker)?;
    let key = query.key.as_deref().filter(|key| !key.is_empty());
    let allowed = match key {
        Some(key) => resource.may_update(&request, key).await?,
        None => resource.may_create(&request).await?,
    };
    if !allowed {
        return Err(laravel::abort(403));
    }

    // Without the script the records lead back to the form, which the page came from.
    let form = state.0.url(&format!("/{slug}/"));
    let back = query
        .back
        .as_deref()
        .map(local_part)
        .filter(|back| back.starts_with(&form) && !back.contains("//"));
    // "Create …": the related resource's form, which comes back to the form with the new record.
    let scripted = request.header("hx-request") == Some("true");
    let create = match back {
        Some(back) if !scripted && picker.creatable && related.has_form() && related.may_create(&request).await? => {
            let mut pairs = form_urlencoded::Serializer::new(String::new());
            pairs.append_pair("pick_for", back);
            pairs.append_pair("pick_field", &field);
            Some(serde_json::json!({
                "url": state.0.url(&format!("/{}/create?{}", related.info().slug, pairs.finish())),
                "label": related.info().create_label(&state.0.i18n, &visit.lang),
            }))
        }
        _ => None,
    };
    // The page is named after the field it fills, under the form it came from.
    let i18n = &state.0.i18n;
    let names = crate::i18n::Names {
        i18n,
        lang: &visit.lang,
    };
    let label = resource
        .field_labels(&names)
        .into_iter()
        .find(|(name, _)| *name == field)
        .map(|(_, label)| label);
    let info = resource.info();
    let mut crumbs = vec![(info.plural(i18n, &visit.lang), Some(state.0.url(&format!("/{slug}"))))];
    if let Some(back) = back {
        let form = match key {
            Some(_) => info.edit_label(i18n, &visit.lang),
            None => info.create_label(i18n, &visit.lang),
        };
        crumbs.push((form, Some(back.to_owned())));
    }
    let page = PickPage {
        search: query.search.as_deref(),
        page: query.page,
        slug: &slug,
        action: state.0.url(&format!("/pick/{slug}/{field}")),
        key,
        back,
        sent_as: format!("_picked[{field}]"),
        create,
        heading: label,
        hint: i18n.get(&visit.lang, "Choose one to put in the form.", &[]),
        crumbs,
    };
    pick_answer(&state, &visit, &request, related.as_ref(), &picker, page).await
}

/// The resource of the records `picker` offers, when the user sees it.
fn picked_resource<U>(state: &State, visit: &Visit<U>, picker: &form::Picker) -> laravel::Result<Arc<dyn AnyResource>> {
    let related = match crate::resource::of_model(&state.0.resources, picker.related) {
        Ok(Some(related)) => related,
        _ => return Err(laravel::abort(404)),
    };
    if !visit.resources.iter().any(|visible| *visible == related.info().slug) {
        return Err(laravel::abort(403));
    }
    Ok(Arc::clone(related))
}

/// What a pick address is asked for, and what its page links to besides its records.
struct PickPage<'a> {
    /// The words to search, as sent.
    search: Option<&'a str>,
    /// Counted from 1.
    page: Option<u64>,
    /// The resource whose table or form the page picks for, lit in the menu.
    slug: &'a str,
    /// The pick address itself, which the search and the pages go to.
    action: String,
    /// The record whose form the pick is for, kept in the page's links.
    key: Option<&'a str>,
    /// The table or form to go back to, already checked to be the one the page picks for.
    back: Option<&'a str>,
    /// The name the picked record's key is added to `back` under.
    sent_as: String,
    /// The "Create …" link, when the page offers one.
    create: Option<Value>,
    /// The page's heading, else the related resource's plural.
    heading: Option<String>,
    /// The line over the records, saying what picking one does.
    hint: String,
    /// The way back, as breadcrumbs: each a label and, but for the last, an address.
    crumbs: Vec<(String, Option<String>)>,
}

/// What a pick address answers, once it knows what `picker` may pick from `related`: the
/// records matching the words searched, 20 a page. A script gets the `<option>`s, and
/// `Navis-Pick-Next` when another page follows; without it the answer is a page with a search,
/// the pages, and each record a link back to `back` with its key added.
async fn pick_answer<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    related: &dyn AnyResource,
    picker: &form::Picker,
    shown: PickPage<'_>,
) -> laravel::Result<Response> {
    let search = shown.search.unwrap_or("").trim().chars().take(100).collect::<String>();
    let page = shown.page.unwrap_or(1).max(1);
    let picked = related
        .pick(
            request,
            crate::resource::Pick {
                owner: picker.owner.map(|owner| owner.name),
                search: &search,
                page,
                narrowing: picker.narrowing.as_ref(),
                title: picker.title.as_ref(),
                editable: picker.editable,
                names: crate::i18n::Names {
                    i18n: &state.0.i18n,
                    lang: &visit.lang,
                },
            },
        )
        .await?;
    if request.header("hx-request") == Some("true") {
        let response = view("navis::pick.options", serde_json::json!({ "records": picked.records })).into_response();
        return Ok(if picked.more {
            response.with_header("Navis-Pick-Next", (page + 1).to_string())
        } else {
            response
        });
    }

    let pick_url = |record_key: &str| {
        shown.back.map(|back| {
            let joiner = if back.contains('?') { '&' } else { '?' };
            let pair: String = form_urlencoded::Serializer::new(String::new())
                .append_pair(&shown.sent_as, record_key)
                .finish();
            format!("{back}{joiner}{pair}")
        })
    };
    let records: Vec<Value> = picked
        .records
        .iter()
        .map(|record| serde_json::json!({ "key": record.key, "title": record.title, "url": pick_url(&record.key) }))
        .collect();
    let here = |page: u64| {
        let mut pairs = form_urlencoded::Serializer::new(String::new());
        if !search.is_empty() {
            pairs.append_pair("search", &search);
        }
        if let Some(key) = shown.key {
            pairs.append_pair("key", key);
        }
        if let Some(back) = shown.back {
            pairs.append_pair("back", back);
        }
        if page > 1 {
            pairs.append_pair("page", &page.to_string());
        }
        let pairs = pairs.finish();
        if pairs.is_empty() {
            shown.action.clone()
        } else {
            format!("{}?{pairs}", shown.action)
        }
    };
    let title = shown
        .heading
        .unwrap_or_else(|| related.info().plural(&state.0.i18n, &visit.lang));
    let current = format!("/{}", shown.slug);
    let mut data = shell::context(
        &state.0,
        &visit.visitor(),
        &Page {
            title: title.clone(),
            current: &current,
        },
    );
    if !shown.crumbs.is_empty() {
        let mut crumbs: Vec<Value> = shown
            .crumbs
            .iter()
            .map(|(label, url)| serde_json::json!({ "label": label, "url": url }))
            .collect();
        crumbs.push(serde_json::json!({ "label": title, "url": null }));
        // On a small screen the breadcrumbs give way to the last of them with an address.
        if let Some((label, Some(url))) = shown.crumbs.last() {
            data["back"] = serde_json::json!({ "label": label, "url": url });
        }
        data["breadcrumbs"] = Value::Array(crumbs);
    }
    data["pick"] = serde_json::json!({
        "hint": shown.hint,
        "action": shown.action,
        "search": search,
        "key": shown.key,
        "back": shown.back,
        "records": records,
        "previous": (page > 1).then(|| here(page - 1)),
        "next": picked.more.then(|| here(page + 1)),
        "create": shown.create,
    });
    Ok(view("navis::pick.page", data).into_response())
}

/// The address to come back to that the request names: the form's `back` field when it was sent,
/// else `?back=` for a form opened again after "create and create another".
#[laravel::query]
pub(crate) struct BackQuery {
    back: Option<String>,
    /// The related list of another record the new record is created from, such as
    /// `customers/5/orders`.
    via: Option<String>,
    /// The form whose picker the new record is for, and the picker's field.
    pick_for: Option<String>,
    pick_field: Option<String>,
    /// The related list whose tab is open under a record's form, by its relation's name.
    related: Option<String>,
    /// The record the form for a new record copies: [`crate::Action::replicate`].
    replicate: Option<String>,
}

/// A form whose picker a related record is created or changed for.
pub(crate) struct PickTarget {
    /// The form's address, such as `/admin/orders/5/edit`.
    form: String,
    field: String,
    picker: form::Picker,
    /// Where the related form goes back to without the script: the picker's own page, which a
    /// form creating a record came from.
    pick_page: String,
}

impl PickTarget {
    /// What the related form keeps about its target.
    fn view(&self) -> Value {
        serde_json::json!({ "for": self.form, "field": self.field, "page": self.pick_page })
    }

    /// The form again, with the record picked.
    fn picked(&self, value: &str) -> String {
        let pair: String = form_urlencoded::Serializer::new(String::new())
            .append_pair(&format!("_picked[{}]", self.field), value)
            .finish();
        format!("{}?{pair}", self.form)
    }
}

/// The form at `form` (its address) with a picker `field` of `related`'s records that creates
/// them, or changes them when `editing`, among the resources the user sees; `None` when
/// anything about it is off.
fn pick_target<U>(
    state: &State,
    visit: &Visit<U>,
    related: &dyn AnyResource,
    form: Option<&str>,
    field: Option<&str>,
    editing: bool,
) -> Option<PickTarget> {
    let (form, field) = (form?, field?);
    let rest = local_part(form).strip_prefix(&state.0.url("/"))?;
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let (slug, key) = match rest.split('/').collect::<Vec<_>>().as_slice() {
        [slug, "create"] => ((*slug).to_owned(), None),
        [slug, key, "edit"] => {
            let key = form_urlencoded::parse(format!("k={key}").as_bytes())
                .next()
                .map(|(_, key)| key.into_owned())?;
            ((*slug).to_owned(), Some(key))
        }
        _ => return None,
    };
    if !visit.resources.contains(&slug) {
        return None;
    }
    let picker = state.0.resources.get(&slug)?.picker(field, state.0.pickers)?;
    let allowed = if editing { picker.editable } else { picker.creatable };
    if picker.related != related.info().model || !allowed {
        return None;
    }
    let form = match &key {
        Some(key) => state
            .0
            .url(&format!("/{slug}/{}/edit", crate::table::list::encode_segment(key))),
        None => state.0.url(&format!("/{slug}/create")),
    };
    let mut pairs = form_urlencoded::Serializer::new(String::new());
    if let Some(key) = &key {
        pairs.append_pair("key", key);
    }
    pairs.append_pair("back", &form);
    let pick_page = state.0.url(&format!("/pick/{slug}/{field}?{}", pairs.finish()));
    Some(PickTarget {
        form,
        field: field.to_owned(),
        picker,
        pick_page,
    })
}

/// `GET {panel}/{resource}/create`: the form for a new record.
pub(crate) async fn create<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(slug): Params<String>,
    Query(query): Query<BackQuery>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    // Kept for the resource's `create`, which takes its arguments as a handler does.
    let (_, request) = split(raw).await?;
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
    let back = back_to(
        &state,
        resource.as_ref(),
        query.back.as_deref().or_else(|| came_from(&request)),
    );
    restore_draft(&request, &state.0.url(&format!("/{slug}/create")))?;
    let picking = pick_target(
        &state,
        &visit,
        resource.as_ref(),
        query.pick_for.as_deref(),
        query.pick_field.as_deref(),
        false,
    );
    let via = match query.via.as_deref() {
        Some(via) => Some(via_of(&state, &visit, &request, resource.as_ref(), via).await?.0),
        None => None,
    };
    let mut sections = match query.replicate.as_deref() {
        Some(key) => resource.replica_form(&request, key, reader(&state, &visit)).await?,
        None => resource.new_form(&request, reader(&state, &visit)).await?,
    };
    let back = match &via {
        // Back to the record whose list the new one joins, unless the list's own page asks.
        Some(via) if query.back.is_none() => via.back.clone(),
        _ => back,
    };
    if let Some(via) = &via {
        via.lock(&mut sections);
    }
    let (template, mut data) = form_data(
        &state,
        &visit,
        resource.as_ref(),
        sections,
        None,
        &back,
        from_dialog(&request),
    )?;
    data["asking"] = request.session()?.pull(ASKING_KEY).unwrap_or_default();
    if let Some(via) = &via {
        data["via"] = Value::from(via.via.clone());
        // The form's own page joins the new record to the same list.
        data["page"] = Value::from(local_part(&request.full_url()));
    }
    if let Some(picking) = &picking {
        data["picking"] = picking.view();
        // Back to choosing, where the form's draft waits.
        if data["back"].is_object() {
            data["back"]["url"] = Value::from(picking.pick_page.clone());
        }
    }
    if !from_dialog(&request) {
        place_blocks(
            &state,
            &visit,
            resource.as_ref(),
            (crate::screen::Which::Create, None),
            &request,
            &mut data,
        )
        .await?;
    }
    Ok(view(template, data).into_response())
}

/// `GET {panel}/{resource}/{key}/edit`: the form for a record.
pub(crate) async fn edit<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key)): Params<(String, String)>,
    Query(query): Query<BackQuery>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    // Kept for the resource's `edit`, which takes its arguments as a handler does.
    let (_, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    restore_draft(
        &request,
        &state
            .0
            .url(&format!("/{slug}/{}/edit", crate::table::list::encode_segment(&key))),
    )?;
    let Some(form) = resource.edit_form(&request, &key, reader(&state, &visit)).await? else {
        return Err(laravel::abort(404));
    };
    // Opened from a related list that takes editing away there is no form; one that takes
    // deleting away offers no delete.
    let limits = relation_limits(&state, &visit, &request, resource.as_ref(), query.via.as_deref()).await?;
    if limits.as_ref().is_some_and(|limits| !limits.edit) {
        return Err(laravel::abort(403));
    }
    let deletes = limits.as_ref().is_none_or(|limits| limits.delete);
    let back = back_to(&state, resource.as_ref(), came_from(&request));
    let editing = Editing {
        key: &key,
        title: &form.title,
        deletable: form.deletable && deletes,
    };
    let dialog = from_dialog(&request);
    let (template, mut data) = form_data(
        &state,
        &visit,
        resource.as_ref(),
        form.sections,
        Some(editing),
        &back,
        dialog,
    )?;
    data["asking"] = request.session()?.pull(ASKING_KEY).unwrap_or_default();
    if let Some(limits) = &limits {
        data["via"] = Value::from(limits.via.clone());
    }
    let page = with_via(&edit_url(&state, &slug, &key), limits.as_ref());
    data["record_actions"] = record_actions(
        &state,
        &visit,
        &request,
        resource.as_ref(),
        (&key, &form.record, deletes),
        dialog,
        (&back, &page),
    )
    .await?;
    if form.viewable
        && !dialog
        && let Some(own) = view_url(&state, &slug, &key)
    {
        // The record's own page between the table and its form.
        let edit = state.0.i18n.get(&visit.lang, "Edit", &[]);
        data["breadcrumbs"] = serde_json::json!([
            data["breadcrumbs"][0].clone(),
            { "label": form.title, "url": own },
            { "label": edit, "url": null },
        ]);
    }
    // The related lists under a form on its page, at their first page; a dialog has none.
    let related = if dialog {
        String::new()
    } else {
        let shown = Shown {
            parent: resource.as_ref(),
            key: &key,
            open: query.related.as_deref(),
            here: edit_url(&state, &slug, &key),
            editable: true,
        };
        cards_and_lists(&state, &visit, &request, shown, form.lists).await?
    };
    let picking = pick_target(
        &state,
        &visit,
        resource.as_ref(),
        query.pick_for.as_deref(),
        query.pick_field.as_deref(),
        true,
    );
    if let Some(mut picking) = picking {
        // Without the script, back to the form, its draft and this record picked.
        let value = match picking.picker.owner {
            Some(owner) => resource.stored(&request, &key, owner.name).await?.unwrap_or_default(),
            None => key.clone(),
        };
        picking.pick_page = picking.picked(&value);
        data["picking"] = picking.view();
        if data["back"].is_object() {
            data["back"]["url"] = Value::from(picking.pick_page);
        }
        // The record is changed here, not deleted, nor anything else done to it.
        if let Some(data) = data.as_object_mut() {
            data.remove("delete");
        }
        data["record_actions"] = Value::Null;
    }
    if !from_dialog(&request) {
        let place = (crate::screen::Which::Edit, Some(&form.record));
        place_blocks(&state, &visit, resource.as_ref(), place, &request, &mut data).await?;
    }
    Ok(view(template, data)
        .with_html("related_lists", laravel::view::Html::raw(related))
        .into_response())
}

/// The cards and related lists under a record's form or values, at their first page.
async fn cards_and_lists<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    shown: Shown<'_>,
    lists: Vec<ListBase>,
) -> laravel::Result<String> {
    let mut related = String::new();
    let mut cards = Vec::new();
    let mut bases = Vec::new();
    for base in lists {
        if base.list.card {
            cards.extend(card_view(state, visit, request, base).await?);
        } else {
            bases.push(base);
        }
    }
    if !cards.is_empty() {
        let mut data = serde_json::json!({ "cards": cards });
        data["lang"] = Value::from(visit.lang.clone());
        related = view("navis::resources._cards", data).render()?.into_string();
    }
    related += &related_lists(state, visit, request, shown, bases).await?;
    Ok(related)
}

/// `GET {panel}/{resource}/{key}`: the record's own page, read only: its values, then its
/// cards and related lists as on its form's page; in a dialog over the table when the resource
/// opens it there and the script asked, without the cards and lists.
pub(crate) async fn show<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key)): Params<(String, String)>,
    Query(query): Query<BackQuery>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    // A page the application wrote for the resource takes its address before a record's key.
    if let Some(page) = state.0.resource_pages.get(&(slug.clone(), key.clone()))
        && page.record.is_none()
    {
        return resource_page(&state, visit, resource.as_ref(), page, None, (parts, &request)).await;
    }
    let info = resource.info();
    let i18n = &state.0.i18n;
    let table = state.0.url(&format!("/{slug}"));
    let plural = info.plural(i18n, &visit.lang);
    let choices = Choices::default();
    let cx = ViewContext {
        lang: &visit.lang,
        i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &table,
        here: &table,
        plural: &plural,
        columns: &choices,
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
    let Some(page) = resource.record_page(&request, &key, &cx).await? else {
        return Err(laravel::abort(404));
    };
    let Some(own) = view_url(&state, &slug, &key) else {
        return Err(laravel::abort(404));
    };
    let (back, listed) = opened_from(&state, resource.as_ref(), &key, query.back.as_deref(), &request);
    let dialog = from_dialog(&request);
    // A dialog walks in the dialog.
    let walk_in = if dialog {
        view_place(&state, resource.as_ref())
    } else {
        Place::Page
    };
    let neighbours = if listed {
        let walk = Walk {
            key: &key,
            back: &back,
            open_in: walk_in,
            page_of: &|key| view_url(&state, &slug, key),
        };
        neighbours(&state, &visit, &request, resource.as_ref(), walk).await?
    } else {
        Value::Null
    };
    // Opened from a related list that takes editing or deleting away, the page doesn't offer them.
    let limits = relation_limits(&state, &visit, &request, resource.as_ref(), query.via.as_deref()).await?;
    // The page the dialog shows, on its own, still leading back to the table.
    let full_page = if listed {
        format!("{own}?back={}", crate::table::list::encode(&back))
    } else {
        own.clone()
    };
    let full_page = with_via(&full_page, limits.as_ref());
    let mut data = if dialog {
        serde_json::json!({
            "lang": visit.lang,
            "title": page.title,
            "form_columns": state.0.form_columns.count(),
            "full_page": &full_page,
        })
    } else {
        let current = format!("/{slug}");
        let mut data = shell::context(
            &state.0,
            &visit.visitor(),
            &Page {
                title: page.title.clone(),
                current: &current,
            },
        );
        data["breadcrumbs"] = serde_json::json!([
            { "label": plural, "url": if listed { &back } else { &table } },
            { "label": page.title, "url": null },
        ]);
        data["back"] = serde_json::json!({ "label": plural, "url": back });
        data
    };
    data["neighbours"] = neighbours;
    data["sections"] = serde_json::to_value(&page.sections)?;
    // The page itself, built of blocks: its sections, each a grid of its values.
    data["record_blocks"] = serde_json::to_value(crate::block::record_blocks(
        &page.sections,
        state.0.form_columns.count(),
    ))?;
    if let Some(form) = &page.form {
        // The edit form shown disabled: what its fields need to draw.
        data["form_sections"] = serde_json::to_value(form)?;
        let mut blocks = serde_json::to_value(crate::block::form_blocks(form, state.0.form_columns.count()))?;
        let names = crate::i18n::Names {
            i18n: &state.0.i18n,
            lang: &visit.lang,
        };
        crate::block::translate_captions(&mut blocks, &names);
        data["disabled_blocks"] = blocks;
        data["action"] = Value::from(edit_url(&state, &slug, &key));
        data["first_day"] = Value::from(shell::first_day(&state.0, &visit.lang));
        data["time_zone"] = Value::from(shell::time_zone(&state.0));
        data["chip_values"] = Value::from(state.0.chip_values);
    }
    data["back_url"] = Value::from(back.clone());
    data["in_dialog"] = Value::from(dialog);
    data["drawer"] = Value::from(view_place(&state, resource.as_ref()) == Place::Drawer);
    let header = HeaderOf {
        key: &key,
        title: &page.title,
        record: &page.record,
        rights: (page.editable, page.deletable),
        limits: limits.as_ref(),
    };
    // Run from the page, an action comes back to it still walking the table it was opened from.
    record_header(
        &state,
        &visit,
        &request,
        resource.as_ref(),
        header,
        dialog,
        (&back, &full_page),
        &mut data,
    )
    .await?;
    let related = if dialog {
        String::new()
    } else {
        let shown = Shown {
            parent: resource.as_ref(),
            key: &key,
            open: query.related.as_deref(),
            here: own,
            editable: page.editable,
        };
        cards_and_lists(&state, &visit, &request, shown, page.lists).await?
    };
    if !dialog {
        let place = (crate::screen::Which::Record, Some(&page.record));
        place_blocks(&state, &visit, resource.as_ref(), place, &request, &mut data).await?;
        let back = listed.then_some(back.as_str());
        data["record_tabs"] = record_tabs(&state, &visit, resource.as_ref(), &key, &request, ("view", back)).await?;
    }
    let template = if dialog {
        "navis::resources.record-dialog"
    } else {
        "navis::resources.record"
    };
    Ok(view(template, data)
        .with_html("related_lists", laravel::view::Html::raw(related))
        .into_response())
}

/// The record a header is of: its key, as an address writes it, what it is called, the record
/// itself, whether the user may change it and delete it, and the related list it was opened
/// from, which may take either away.
struct HeaderOf<'a> {
    key: &'a str,
    title: &'a str,
    record: &'a crate::resource::Record,
    rights: (bool, bool),
    limits: Option<&'a RelationLimits>,
}

/// A record's header, the same on its own page, in its dialog and on the pages the application
/// wrote for it: Edit and Delete as the user may, and the row actions offered on the record.
/// `back` is the table the page was opened from, where a delete leads, and `here` the page
/// itself, which its actions come back to.
#[allow(clippy::too_many_arguments)]
async fn record_header<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    resource: &dyn AnyResource,
    of: HeaderOf<'_>,
    dialog: bool,
    (back, here): (&str, &str),
    data: &mut Value,
) -> laravel::Result<()> {
    let slug = &resource.info().slug;
    let (mut editable, mut deletable) = of.rights;
    if let Some(limits) = of.limits {
        editable &= limits.edit;
        deletable &= limits.delete;
        data["via"] = Value::from(limits.via.clone());
    }
    data["edit"] = if editable {
        let url = with_via(&edit_url(state, slug, of.key), of.limits);
        serde_json::json!({ "url": url, "attrs": opener(&url, resource.place(true)) })
    } else {
        Value::Null
    };
    if deletable {
        data["delete"] = serde_json::json!({
            "url": state.0.url(&format!("/{slug}/actions/delete")),
            "key": of.key,
            "question": state.0.i18n.get(&visit.lang, "Delete :title?", &[("title", of.title.to_owned())]),
        });
    }
    data["record_actions"] = record_actions(
        state,
        visit,
        request,
        resource,
        (of.key, of.record, of.limits.is_none_or(|limits| limits.delete)),
        dialog,
        (back, here),
    )
    .await?;
    Ok(())
}

/// Where a record's page was opened from, as `back` or the page before it says, and whether that
/// is the resource's table, whose records on either side the page then leads to. Reached from a
/// page of the same record, such as after one of its actions or from another of its tabs, the
/// page leads back where that one was opened from, never to itself.
fn opened_from(
    state: &State,
    resource: &dyn AnyResource,
    key: &str,
    back: Option<&str>,
    request: &Request,
) -> (String, bool) {
    let table = state.0.url(&format!("/{}", resource.info().slug));
    let own_key = crate::table::list::encode_segment(key);
    let source = match back.or_else(|| came_from(request)) {
        Some(source) if any_record_page_key(state, &table, local_part(source)) == Some(&own_key) => {
            back_of(local_part(source))
        }
        source => source.map(str::to_owned),
    };
    let source = source.as_deref();
    let back = back_to(state, resource, source);
    let listed =
        source.map(local_part) == Some(back.as_str()) && (back == table || back.starts_with(&format!("{table}?")));
    (back, listed)
}

/// How a record's page walks the table it was opened from: the record's key, that table
/// (`back`), where the records on either side open, and the address of the same page of
/// another record.
struct Walk<'a> {
    key: &'a str,
    back: &'a str,
    open_in: Place,
    page_of: &'a (dyn Fn(&str) -> Option<String> + Sync),
}

/// The records before and after a record in the table its page was opened from, in that
/// table's search, filters, sort and page, each leading back to that table.
async fn neighbours<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    resource: &dyn AnyResource,
    walk: Walk<'_>,
) -> laravel::Result<Value> {
    let info = resource.info();
    let plural = info.plural(&state.0.i18n, &visit.lang);
    let table = state.0.url(&format!("/{}", info.slug));
    let choices = Choices::default();
    let cx = ViewContext {
        lang: &visit.lang,
        i18n: &state.0.i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &table,
        here: &table,
        plural: &plural,
        columns: &choices,
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
    let list = ListState::from_query(walk.back.split_once('?').map_or("", |(_, query)| query));
    let found = resource.neighbours(request, walk.key, &list, &cx).await?;
    let link = |(key, page): (String, u64)| {
        (walk.page_of)(&key).map(|url| {
            format!(
                "{url}?back={}",
                crate::table::list::encode(&list.with_page(page).url(&table))
            )
        })
    };
    let previous = found.previous.and_then(link);
    let next = found.next.and_then(link);
    Ok(serde_json::json!({
        "previous_attrs": previous.as_deref().map_or_else(|| serde_json::json!({}), |url| opener(url, walk.open_in)),
        "next_attrs": next.as_deref().map_or_else(|| serde_json::json!({}), |url| opener(url, walk.open_in)),
        "previous": previous,
        "next": next,
    }))
}

/// The row actions offered on a record's own form, with where they are sent and where they come
/// back to: the record's page, or the table a dialog was opened over. `null` when there is none.
async fn record_actions<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    resource: &dyn AnyResource,
    (key, record, deletes): (&str, &crate::resource::Record, bool),
    dialog: bool,
    (back, page): (&str, &str),
) -> laravel::Result<Value> {
    let info = resource.info();
    let plural = info.plural(&state.0.i18n, &visit.lang);
    let url = state.0.url(&format!("/{}", info.slug));
    let choices = Choices::default();
    let cx = ViewContext {
        lang: &visit.lang,
        i18n: &state.0.i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &url,
        here: &url,
        plural: &plural,
        columns: &choices,
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
    let buttons = resource.record_actions(request, record, deletes, &cx).await?;
    if buttons.is_empty() {
        return Ok(Value::Null);
    }
    let back = if dialog { back } else { page };
    Ok(serde_json::json!({ "url": url, "key": key, "back": back, "items": buttons }))
}

/// The session key of a field action's question, asked on the form's page it sends the browser
/// back to when the script didn't ask it.
const ASKING_KEY: &str = "navis.asking";

/// Where the session keeps a form's draft while its user chooses a record on a page of its own:
/// the form's address and what it held.
const DRAFT_KEY: &str = "navis.draft";

/// How long, in seconds, a form's draft waits in the session for its user to come back with a
/// pick.
const DRAFT_SECONDS: i64 = 60 * 60;

/// The most a form's draft takes in the session, in bytes of JSON: a session may live in a
/// cookie or a small row.
const DRAFT_BYTES: usize = 32 * 1024;

/// Leaves out the draft's longest values until it fits in [`DRAFT_BYTES`]: the user finds those
/// fields empty when they come back, the others as they left them.
fn trim_draft(input: &mut serde_json::Map<String, Value>) {
    let size = |value: &Value| serde_json::to_string(value).map_or(0, |json| json.len());
    let mut total = size(&Value::Object(input.clone()));
    while total > DRAFT_BYTES {
        let Some((name, bytes)) = input
            .iter()
            .map(|(name, value)| (name.clone(), size(value)))
            .max_by_key(|(_, bytes)| *bytes)
        else {
            return;
        };
        input.remove(&name);
        total = total.saturating_sub(bytes);
    }
}

/// Everything a form sent, as its input struct will read it.
async fn sent_values(request: &mut Request) -> laravel::Result<serde_json::Map<String, Value>> {
    let kept = Arc::new(Mutex::new(serde_json::Map::new()));
    let into = Arc::clone(&kept);
    request.transform_input(move |input| {
        *into.lock().unwrap_or_else(PoisonError::into_inner) = input.clone();
    });
    let _: FieldActionSent = request.validate().await?;
    Ok(std::mem::take(
        &mut *kept.lock().unwrap_or_else(PoisonError::into_inner),
    ))
}

/// A sent value as text: what a form sends for one field.
fn sent_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// What the form sent to its pickers: nothing is read when it has none.
async fn sent_picks(
    resource: &dyn AnyResource,
    request: &mut Request,
) -> laravel::Result<serde_json::Map<String, Value>> {
    let fields = resource.picker_fields();
    if fields.is_empty() {
        return Ok(serde_json::Map::new());
    }
    let mut sent = sent_values(request).await?;
    sent.retain(|name, _| fields.contains(&name.as_str()));
    Ok(sent)
}

/// The picks the form sent that its pickers don't offer, as messages at their fields: a value
/// outside the related resource's scope or the field's options, or, where the user doesn't see
/// the related records, any other than the record's own.
async fn refused_picks<U>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    request: &Request,
    sent: &serde_json::Map<String, Value>,
    key: Option<&str>,
) -> laravel::Result<Option<InvalidInput>> {
    let mut refused = Vec::new();
    for field in resource.picker_fields() {
        let Some(picker) = resource.picker(field, state.0.pickers) else {
            continue;
        };
        let Ok(Some(related)) = crate::resource::of_model(&state.0.resources, picker.related) else {
            continue;
        };
        let sees = visit.resources.iter().any(|visible| *visible == related.info().slug);
        if picker.many {
            // Every record picked, in one query; who doesn't see them changes none of the links.
            let values: Vec<String> = match sent.get(field) {
                Some(Value::Array(values)) => values.iter().filter_map(sent_text).collect(),
                Some(value) => sent_text(value).into_iter().collect(),
                None => Vec::new(),
            };
            let values: Vec<String> = values.into_iter().filter(|value| !value.is_empty()).collect();
            if sees && !values.is_empty() && !related.offers_all(request, &picker, &values).await? {
                refused.push(field);
            }
            continue;
        }
        // One record: a list or anything else that isn't a key is refused, not passed over.
        let value = match sent.get(field) {
            None | Some(Value::Null) => continue,
            Some(sent_value) => match sent_text(sent_value) {
                Some(value) if value.is_empty() => continue,
                Some(value) => value,
                None => {
                    refused.push(field);
                    continue;
                }
            },
        };
        let offered = if sees {
            related.offers(request, &picker, &value).await?
        } else {
            match key {
                Some(key) => resource.stored(request, key, field).await?.as_deref() == Some(value.as_str()),
                None => false,
            }
        };
        if !offered {
            refused.push(field);
        }
    }
    if refused.is_empty() {
        return Ok(None);
    }
    let message = state.0.i18n.get(&visit.lang, "Choose one of the offered records.", &[]);
    Ok(Some(refused.into_iter().fold(InvalidInput::new(), |errors, field| {
        errors.with(field, message.clone())
    })))
}

/// A form opened again with `?_picked[field]=value`, from the page its user chose a record on:
/// what it held before, kept once in the session, with the pick, as what was sent.
fn restore_draft(request: &Request, form: &str) -> laravel::Result<()> {
    let picked: Vec<(String, String)> = form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .filter_map(|(name, value)| {
            let field = name.strip_prefix("_picked[")?.strip_suffix(']')?;
            Some((field.to_owned(), value.into_owned()))
        })
        .collect();
    if picked.is_empty() {
        return Ok(());
    }
    let session = request.session()?;
    // A draft left longer than that is forgotten: the form comes back as the record holds it.
    let since = laravel::now().timestamp().as_second() - DRAFT_SECONDS;
    let mut input = session
        .pull::<Value>(DRAFT_KEY)
        .filter(|draft| draft["form"] == form)
        .filter(|draft| draft["at"].as_i64().is_some_and(|at| at >= since))
        .and_then(|draft| draft["input"].as_object().cloned())
        .unwrap_or_default();
    for (field, value) in picked {
        // A field of several records gets one more.
        match input.get_mut(&field) {
            Some(Value::Array(values)) => {
                if !values.iter().any(|kept| kept.as_str() == Some(value.as_str())) {
                    values.push(Value::String(value));
                }
            }
            _ => {
                input.insert(field, Value::String(value));
            }
        }
    }
    session.now("_old_input", input);
    Ok(())
}

/// `POST {panel}/{resource}/fields/{field}/pick`: the form for a new record, sent by its
/// "Choose…" button without the script. Its draft waits in the session while the user chooses on
/// the picker's page, which leads back to the form.
pub(crate) async fn choose<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, field)): Params<(String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    choose_for(auth, state, slug, None, field, request).await
}

/// `POST {panel}/{resource}/{key}/fields/{field}/pick`: as [`choose`], for a record's form.
pub(crate) async fn choose_for_record<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, field)): Params<(String, String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    choose_for(auth, state, slug, Some(key), field, request).await
}

async fn choose_for<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    slug: String,
    key: Option<String>,
    field: String,
    mut request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let Some(picker) = resource.picker(&field, state.0.pickers) else {
        return Err(laravel::abort(404));
    };
    let form = match key.as_deref() {
        Some(key) => state
            .0
            .url(&format!("/{slug}/{}/edit", crate::table::list::encode_segment(key))),
        None => state.0.url(&format!("/{slug}/create")),
    };
    let mut input = sent_values(&mut request).await?;
    input.remove("_token");
    // Never a password or another secret, nor a file, in the session.
    for unkept in resource.unkept_fields() {
        input.remove(unkept);
    }
    let sent = input.get(&field).and_then(sent_text).filter(|value| !value.is_empty());
    trim_draft(&mut input);
    let at = laravel::now().timestamp().as_second();
    request
        .session()?
        .put(DRAFT_KEY, serde_json::json!({ "form": form, "input": input, "at": at }));
    let (mut new, mut change) = (false, false);
    for (name, _) in form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes()) {
        new |= name == "new";
        change |= name == "edit";
    }
    let related = crate::resource::of_model(&state.0.resources, picker.related)
        .ok()
        .flatten()
        .filter(|related| visit.resources.contains(&related.info().slug));
    let pairs: String = form_urlencoded::Serializer::new(String::new())
        .append_pair("pick_for", &form)
        .append_pair("pick_field", &field)
        .finish();
    // "Create …": the related resource's form, which comes back with the record it creates.
    if let Some(related) = related.as_ref().filter(|_| new && picker.creatable) {
        let create = state.0.url(&format!("/{}/create?{pairs}", related.info().slug));
        return Ok(Redirect::to(create).into_response());
    }
    // "Edit …": the picked record's form, which comes back with it picked; the form again
    // when the record picked isn't one the user may change.
    if let (Some(related), true, Some(value)) = (related.as_ref(), change && picker.editable, sent.as_deref()) {
        let offered = related.offer(&request, &picker, Some(value)).await?;
        let picked = form_urlencoded::Serializer::new(String::new())
            .append_pair(&format!("_picked[{field}]"), value)
            .finish();
        let to = match offered.current.and_then(|record| record.edit) {
            Some(key) => state.0.url(&format!(
                "/{}/{}/edit?{pairs}",
                related.info().slug,
                crate::table::list::encode_segment(&key)
            )),
            None => format!("{form}?{picked}"),
        };
        return Ok(Redirect::to(to).into_response());
    }
    let mut pairs = form_urlencoded::Serializer::new(String::new());
    if let Some(key) = key.as_deref() {
        pairs.append_pair("key", key);
    }
    pairs.append_pair("back", &form);
    let pick = state.0.url(&format!("/pick/{slug}/{field}?{}", pairs.finish()));
    Ok(Redirect::to(pick).into_response())
}

/// What a form sends to one of its fields' actions besides its fields: the table to come back
/// to, and that the action's question was answered.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct FieldActionSent {
    #[serde(default)]
    back: Option<String>,
    #[serde(default, rename = "_confirmed")]
    confirmed: Option<String>,
}

/// `POST {panel}/{resource}/fields/{field}/{action}`: a field's action in the form for a new
/// record.
pub(crate) async fn new_field_action<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, field, action)): Params<(String, String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    field_action(&auth, &state, &slug, None, (&field, &action), split(raw).await?).await
}

/// `POST {panel}/{resource}/{key}/fields/{field}/{action}`: a field's action in a record's form.
pub(crate) async fn record_field_action<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, field, action)): Params<(String, String, String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    field_action(&auth, &state, &slug, Some(&key), (&field, &action), split(raw).await?).await
}

/// A field's action, sent from its button with everything the form holds. It runs on that, and
/// the form comes back with the values the action set and what the user typed: with the script
/// in place, without it as the form's page. Nothing is saved. An action with a question asks it
/// in the form first when the script didn't, with a button that answers it. The action's closure
/// takes its arguments from `parts`, the visit's context in their extensions.
async fn field_action<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    slug: &str,
    key: Option<&str>,
    (field, action): (&str, &str),
    (mut parts, mut request): (Parts, Request),
) -> laravel::Result<Response> {
    let visit = match enter(auth, state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    parts.extensions.insert(crate::page::ErasedPage::current(&request)?);
    let resource = resource_of(state, &visit, slug)?;
    if !resource.has_form() {
        return Err(laravel::abort(404));
    }
    // Lists as a save reads them: no empty word from a box of words, whose typing box is sent too.
    as_lists(&mut request, resource.list_shapes());
    // Everything the form holds, as the user typed it.
    let kept = Arc::new(Mutex::new(serde_json::Map::new()));
    let into = Arc::clone(&kept);
    request.transform_input(move |input| {
        *into.lock().unwrap_or_else(PoisonError::into_inner) = input.clone();
    });
    let sent: FieldActionSent = request.validate().await?;
    let values = std::mem::take(&mut *kept.lock().unwrap_or_else(PoisonError::into_inner));
    let sent_to = crate::resource::FieldSent {
        values,
        confirmed: sent.confirmed.is_some(),
    };
    let ran = resource
        .field_action((&request, parts), key, field, action, sent_to)
        .await?;
    let back = back_to(state, resource.as_ref(), sent.back.as_deref());
    let script = request.header("hx-request") == Some("true");
    let i18n = &state.0.i18n;
    let mut asking = Value::Null;
    let mut notices = Vec::new();
    let mut invalid = None;
    match ran {
        FieldRan::Asks {
            question,
            explain,
            label,
            color,
            title,
        } => {
            let info = resource.info();
            let title = title.unwrap_or_else(|| info.new_title(i18n, &visit.lang));
            let args = [
                ("title", title),
                ("label", info.label(i18n, &visit.lang).to_lowercase()),
                ("plural", info.plural(i18n, &visit.lang).to_lowercase()),
            ];
            asking = serde_json::json!({
                "question": i18n.get(&visit.lang, &question, &args),
                "explain": explain.map(|text| i18n.get(&visit.lang, &text, &[])),
                "label": i18n.get(&visit.lang, &label, &[]),
                "color": color,
                "url": request.path(),
            });
        }
        FieldRan::Done(done) if !done.invalid.is_empty() => {
            // What the form holds won't do: the form again with the messages at their fields.
            let errors = done
                .invalid
                .iter()
                .fold(InvalidInput::new(), |errors, (name, message)| {
                    errors.with(*name, i18n.get(&visit.lang, message, &[]))
                });
            if !script {
                return Err(ValidationError::Invalid(errors).into());
            }
            invalid = Some(errors);
        }
        FieldRan::Done(done) => {
            if let Some(notice) = &done.notice {
                notices.push(shown_notice(state, &visit.lang, notice));
            }
            if let Some(next) = done.redirect {
                request.session()?.flash(NOTICES_KEY, notices);
                if script {
                    let location = serde_json::json!({ "path": next, "target": "body", "swap": "morph:innerHTML" });
                    return Ok(().into_response().with_header("hx-location", header_json(&location)));
                }
                return Ok(Redirect::to(next).into_response());
            }
            let set = as_the_form_shows_it(done.set, &resource.money_fields(), &visit.lang);
            request.transform_input(move |input| {
                for (name, value) in &set {
                    input.insert((*name).to_owned(), value.clone());
                }
            });
        }
    }
    // Without the script: back to the form's page, which shows what the form holds now from
    // the session, so a reload doesn't send the action again.
    if !script {
        let session = request.session()?;
        session.flash(NOTICES_KEY, notices);
        if !asking.is_null() {
            session.flash(ASKING_KEY, asking);
        }
        let page = match key {
            Some(key) => state
                .0
                .url(&format!("/{slug}/{}/edit", crate::table::list::encode_segment(key))),
            None => state.0.url(&format!("/{slug}/create")),
        };
        return Ok(Redirect::to(page).with_input(&request).into_response());
    }
    // The form again, with what it holds now, its pickers' records included.
    let picks = sent_picks(resource.as_ref(), &mut request).await?;
    let reader = Reader {
        sent: Some(&picks),
        ..reader(state, &visit)
    };
    let (sections, editing, record) = match key {
        Some(key) => match resource.edit_form(&request, key, reader).await? {
            Some(form) => (
                form.sections,
                Some((key, form.title, form.deletable)),
                Some(form.record),
            ),
            None => return Err(laravel::abort(404)),
        },
        None => (resource.new_form(&request, reader).await?, None, None),
    };
    let editing = editing.as_ref().map(|(key, title, deletable)| Editing {
        key,
        title,
        deletable: *deletable,
    });
    let (template, mut data) = form_data(
        state,
        &visit,
        resource.as_ref(),
        sections,
        editing,
        &back,
        from_dialog(&request),
    )?;
    if key.is_some() {
        limit_form(state, &visit, &request, resource.as_ref(), &mut data).await?;
    }
    data["asking"] = asking;
    if !from_dialog(&request) {
        let which = if key.is_some() {
            crate::screen::Which::Edit
        } else {
            crate::screen::Which::Create
        };
        place_blocks(
            state,
            &visit,
            resource.as_ref(),
            (which, record.as_ref()),
            &request,
            &mut data,
        )
        .await?;
    }
    let form = view(template, data).with_input(&request);
    if let Some(errors) = invalid {
        return Ok(form
            .with_errors(errors)
            .with_status(StatusCode::UNPROCESSABLE_ENTITY)
            .into_response());
    }
    let response = form.into_response();
    if !notices.is_empty() {
        let close_after = shell::close_after(&state.0);
        let views: Vec<Value> = notices.iter().map(|notice| notice.view(close_after)).collect();
        let trigger = serde_json::json!({ "navis:notify": { "notifications": views } });
        return Ok(response.with_header("hx-trigger", header_json(&trigger)));
    }
    Ok(response)
}

/// The values a field's action set, as the form's boxes show them: text, `1` or `0` for a box to
/// tick, and an amount of money in whole units of the user's language (`19,99`), whether the
/// field keeps cents or whole units, as the form reads it back when it is saved.
fn as_the_form_shows_it(set: Vec<(&'static str, Value)>, money: &[Money], lang: &str) -> Vec<(&'static str, Value)> {
    let formats = crate::format::Formats::new(lang);
    set.into_iter()
        .map(|(name, value)| {
            let money = money.iter().find(|money| money.field == name);
            let shown = match (money, &value) {
                (Some(money), Value::Number(amount)) if money.minor && amount.as_i64().is_some() => Value::String(
                    form::minor_as_shown(i128::from(amount.as_i64().unwrap_or_default()), money, &formats),
                ),
                (Some(money), Value::Number(amount)) if !money.minor => {
                    Value::String(form::whole_as_shown(&amount.to_string(), money, &formats))
                }
                (Some(money), Value::String(amount)) if !money.minor => {
                    Value::String(form::whole_as_shown(amount, money, &formats))
                }
                _ => crate::action::as_typed(&value),
            };
            (name, shown)
        })
        .collect()
}

/// What a form sends besides its fields: the table to come back to, and whether to open the
/// form again for another record.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct Sent {
    #[serde(default)]
    back: Option<String>,
    #[serde(default, rename = "_another")]
    another: Option<String>,
    /// The file fields whose file the user asked to remove.
    #[serde(default, rename = "_remove")]
    remove: Vec<String>,
    /// The stored files the user asked to remove from fields of several files.
    #[serde(default, rename = "_drop")]
    drop: Vec<String>,
    /// The form whose picker the new record is for, and the picker's field.
    #[serde(default, rename = "_pick_for")]
    pick_for: Option<String>,
    #[serde(default, rename = "_pick_field")]
    pick_field: Option<String>,
    /// The related list of another record the new record is created from.
    #[serde(default, rename = "_via")]
    via: Option<String>,
}

/// `POST {panel}/{resource}`: creates a record from the form.
pub(crate) async fn store<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(slug): Params<String>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, mut request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    if let Some(page) = state.0.pages.get(&slug) {
        if !visit.pages.iter().any(|seen| seen == &slug) {
            return Err(laravel::abort(403));
        }
        return page_submit(&state, visit, page, None, (parts, &request)).await;
    }
    let resource = resource_of(&state, &visit, &slug)?;
    let typed = as_the_input_struct_reads_it(&mut request, &resource_shapes(resource.as_ref()), &state.0.timezone);
    without_unsent(&mut request, resource.unsent_fields(false));
    let sent: Sent = request.validate().await?;
    let via = match sent.via.as_deref() {
        Some(via) => Some(via_of(&state, &visit, &request, resource.as_ref(), via).await?),
        None => None,
    };
    if let Some((via, _)) = via.as_ref().filter(|(via, _)| !via.foreign_key.is_empty()) {
        // Tied to the list's record, whatever the form sent.
        let (field, value) = (via.foreign_key, via.value.clone());
        request.transform_input(move |input| {
            input.insert(field.to_owned(), Value::String(value.clone()));
        });
    }
    let picks = sent_picks(resource.as_ref(), &mut request).await?;
    let picking = pick_target(
        &state,
        &visit,
        resource.as_ref(),
        sent.pick_for.as_deref(),
        sent.pick_field.as_deref(),
        false,
    );
    let (shown, within) = match via {
        Some((shown, query)) => (Some(shown), Some(query)),
        None => (None, None),
    };
    let via = within.zip(shown.as_ref()).map(|(query, shown)| crate::resource::Via {
        query,
        foreign_key: shown.foreign_key,
        attach: shown.attach.clone(),
    });
    let saved = match refused_picks(&state, &visit, resource.as_ref(), &request, &picks, None).await? {
        Some(errors) => Saved::Invalid(errors),
        None => {
            resource
                .store(
                    &request,
                    picking.as_ref().map(|picking| &picking.picker),
                    visit.seen(&state),
                    via,
                )
                .await?
        }
    };
    let saved = match saved {
        Saved::Outside(field) => {
            let message = state
                .0
                .i18n
                .get(&visit.lang, "This list can't add records that way.", &[]);
            Saved::Invalid(InvalidInput::new().with(field, message))
        }
        saved => saved,
    };
    if matches!(saved, Saved::Invalid(_)) {
        typed.put_back(&mut request);
    }
    let sending = Sending {
        picks: &picks,
        picking: picking.as_ref(),
        via: shown.as_ref(),
    };
    answer(&state, &visit, resource.as_ref(), &request, sending, saved, None).await
}

/// `POST {panel}/{resource}/{key}`: saves a record from the form.
pub(crate) async fn update<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key)): Params<(String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, mut request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    if let Some(page) = state.0.resource_pages.get(&(slug.clone(), key.clone()))
        && page.record.is_none()
    {
        page_record(resource.as_ref(), page, None, &request).await?;
        return page_submit(&state, visit, page, None, (parts, &request)).await;
    }
    without_empty_passwords(&mut request, resource.password_fields());
    let typed = as_the_input_struct_reads_it(&mut request, &resource_shapes(resource.as_ref()), &state.0.timezone);
    without_unsent(&mut request, resource.unsent_fields(true));
    let sent: Sent = request.validate().await?;
    // Sent from a page opened from a related list that takes editing away, nothing is saved.
    let limits = relation_limits(&state, &visit, &request, resource.as_ref(), sent.via.as_deref()).await?;
    if limits.is_some_and(|limits| !limits.edit) {
        return Err(laravel::abort(403));
    }
    let picking = pick_target(
        &state,
        &visit,
        resource.as_ref(),
        sent.pick_for.as_deref(),
        sent.pick_field.as_deref(),
        true,
    );
    let removed = crate::resource::Removed {
        fields: sent.remove,
        files: sent.drop,
    };
    let picks = sent_picks(resource.as_ref(), &mut request).await?;
    let saved = match refused_picks(&state, &visit, resource.as_ref(), &request, &picks, Some(&key)).await? {
        Some(errors) => Saved::Invalid(errors),
        None => {
            let picker = picking.as_ref().map(|picking| &picking.picker);
            resource
                .update(&request, &key, removed, picker, visit.seen(&state))
                .await?
        }
    };
    if matches!(saved, Saved::Invalid(_)) {
        typed.put_back(&mut request);
    }
    let sending = Sending {
        picks: &picks,
        picking: picking.as_ref(),
        via: None,
    };
    answer(&state, &visit, resource.as_ref(), &request, sending, saved, Some(&key)).await
}

/// Turns the moments a form sends, written on the panel's clock without a zone as the browser's
/// date-and-time control writes them (`2026-12-04T10:30`), into moments in time
/// (`2026-12-04T08:30:00Z` on Kyiv's winter clock), which a `Timestamp` field reads. Anything
/// else, such as an empty field or a value with its own zone, is left as it is.
/// What the form sent, written as its input struct reads it: moments on the panel's clock in
/// UTC, and amounts of money in the units the field holds. Returns what was typed in those
/// fields, so a form sent back with what is wrong shows it as typed.
fn as_the_input_struct_reads_it(request: &mut Request, shapes: &Shapes, zone: &TimeZone) -> Typed {
    let mut fields = shapes.moments.clone();
    fields.extend(shapes.money.iter().map(|money| money.field));
    let typed = Typed::of(request, fields);
    on_the_panels_clock(request, shapes.moments.clone(), zone);
    in_the_fields_units(request, shapes.money.clone());
    as_lists(request, shapes.lists.clone());
    without_new_files(request, shapes.file_lists.clone());
    typed
}

/// What the fields of a resource's form need before its input struct reads them.
fn resource_shapes(resource: &dyn AnyResource) -> Shapes {
    Shapes {
        moments: resource.moment_fields(),
        money: resource.money_fields(),
        lists: resource.list_shapes(),
        file_lists: resource.file_lists(),
    }
}

/// A field of several files with no new one sent: a browser leaves it out, and the input
/// struct reads it as an empty list.
fn without_new_files(request: &mut Request, fields: Vec<&'static str>) {
    if fields.is_empty() {
        return;
    }
    request.transform_input(move |input| {
        for field in &fields {
            input
                .entry((*field).to_owned())
                .or_insert_with(|| Value::Array(Vec::new()));
        }
    });
}

/// The fields the form doesn't send, shown disabled or not at all, left out of what came: a
/// value someone sent for one anyway never reaches the input struct. Added after the other
/// rewrites, which may put a field back, such as an empty list.
fn without_unsent(request: &mut Request, fields: Vec<&'static str>) {
    if fields.is_empty() {
        return;
    }
    request.transform_input(move |input| {
        for field in &fields {
            input.remove(*field);
        }
    });
}

/// A password field the browser sent empty, as it sends one nobody typed in, left out: a
/// `Sometimes` field then keeps the record's password, and any other is required as before.
fn without_empty_passwords(request: &mut Request, fields: Vec<&'static str>) {
    if fields.is_empty() {
        return;
    }
    request.transform_input(move |input| {
        for field in &fields {
            if input
                .get(*field)
                .is_some_and(|value| value.is_null() || value.as_str() == Some(""))
            {
                input.remove(*field);
            }
        }
    });
}

/// Lists and maps as their input struct reads them; see [`form::tidy_list`]. A form sent back
/// with what is wrong shows them tidied, so an error about the second row is about the row
/// shown second.
fn as_lists(request: &mut Request, shapes: Vec<(&'static str, form::ListShape)>) {
    if shapes.is_empty() {
        return;
    }
    request.transform_input(move |input| {
        for (field, shape) in &shapes {
            let tidy = form::tidy_list(input.remove(*field), shape);
            input.insert((*field).to_owned(), tidy);
        }
    });
}

/// What the user typed in the fields the panel rewrites before the input struct reads them.
struct Typed(Arc<Mutex<Vec<(&'static str, Value)>>>);

impl Typed {
    fn of(request: &mut Request, fields: Vec<&'static str>) -> Self {
        let kept = Arc::new(Mutex::new(Vec::new()));
        if !fields.is_empty() {
            let into = Arc::clone(&kept);
            request.transform_input(move |input| {
                let mut kept = into.lock().unwrap_or_else(PoisonError::into_inner);
                for field in &fields {
                    if let Some(value) = input.get(*field) {
                        kept.push((*field, value.clone()));
                    }
                }
            });
        }
        Self(kept)
    }

    fn put_back(self, request: &mut Request) {
        let typed = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        if typed.is_empty() {
            return;
        }
        request.transform_input(move |input| {
            for (field, value) in &typed {
                input.insert((*field).to_owned(), value.clone());
            }
        });
    }
}

/// Amounts typed as people write them (`1 234,50`) as the field takes them: `123450` for a field
/// that holds cents, `1234.50` for one that holds the amount. An amount that can't be read is
/// left as typed, for the input struct's rules to report.
fn in_the_fields_units(request: &mut Request, fields: Vec<Money>) {
    if fields.is_empty() {
        return;
    }
    // A currency's decimals don't depend on the language.
    let formats = crate::format::Formats::new("en");
    let fields: Vec<(Money, u32)> = fields
        .into_iter()
        .map(|money| {
            let digits = formats.currency_digits(money.currency.code());
            (money, digits)
        })
        .collect();
    request.transform_input(move |input| {
        for (money, digits) in &fields {
            let Some(Value::String(text)) = input.get_mut(money.field) else {
                continue;
            };
            let Some(amount) = form::in_smallest_units(text, *digits) else {
                continue;
            };
            *text = if money.minor {
                amount.to_string()
            } else {
                form::in_whole_units(i128::from(amount), *digits)
            };
        }
    });
}

fn on_the_panels_clock(request: &mut Request, fields: Vec<&'static str>, zone: &TimeZone) {
    if fields.is_empty() {
        return;
    }
    let zone = zone.clone();
    request.transform_input(move |input| {
        for field in &fields {
            let Some(Value::String(text)) = input.get_mut(*field) else {
                continue;
            };
            let Ok(local) = text.parse::<civil::DateTime>() else {
                continue;
            };
            if let Ok(moment) = zone.to_timestamp(local) {
                *text = moment.to_string();
            }
        }
    });
}

/// JSON for a response header, such as htmx's: a header holds printable ASCII only, so every
/// other character, a control character such as DEL included, is written as a JSON escape
/// (`"Створено"` as `"\u0421\u0442…"`), which reads back as the same text.
fn header_json(value: &Value) -> String {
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

/// What a form sent that its answer needs: the records its pickers picked, and the form whose
/// picker the new record is for.
#[derive(Clone, Copy)]
struct Sending<'a> {
    picks: &'a serde_json::Map<String, Value>,
    picking: Option<&'a PickTarget>,
    /// The related list of another record the new record is created from.
    via: Option<&'a ViaShown>,
}

/// The answer to a sent form.
///
/// - Saved: back to the table, saying so; or, after "create and create another", the empty form
///   again. A page form is redirected; a dialog asks the script to load the table in place, or
///   gets its empty form.
/// - Invalid: a page form goes back to itself with the errors, the framework's way; a dialog gets
///   its form again with the errors, which the script puts in place of the one sent.
/// - Created or changed for another form's picker: the dialog asks the script to pick it there
///   (`navis:picked`); a page goes back to that form with the pick.
async fn answer<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    request: &Request,
    sending: Sending<'_>,
    saved: Saved,
    key: Option<&str>,
) -> laravel::Result<Response> {
    let Sending { picks, picking, via } = sending;
    // What is wrong, said of each field by its label, in the reader's language.
    let saved = match saved {
        Saved::Invalid(errors) => {
            let labels = resource.field_labels(&reader(state, visit).names());
            Saved::Invalid(crate::i18n::relabel(errors, &labels, &state.0.i18n, &visit.lang))
        }
        saved => saved,
    };
    let sent: Sent = request.validate().await?;
    let back = back_to(state, resource, sent.back.as_deref());
    let dialog = from_dialog(request);
    let script = dialog || from_page_script(request);
    match (saved, picking) {
        (Saved::Missing, _) => Err(laravel::abort(404)),
        // Turned into what is wrong at its field by the route that created it.
        (Saved::Outside(_), _) => Err(laravel::abort(422)),
        (Saved::Invalid(errors), picking) if script => {
            // The records picked, which the form shows as sent.
            let reader = Reader {
                sent: Some(picks),
                ..reader(state, visit)
            };
            let (editing, sections, record) = match key {
                Some(key) => match resource.edit_form(request, key, reader).await? {
                    Some(form) => (
                        Some((key, form.title, form.deletable)),
                        form.sections,
                        Some(form.record),
                    ),
                    None => return Err(laravel::abort(404)),
                },
                None => {
                    let mut sections = resource.new_form(request, reader).await?;
                    if let Some(via) = via {
                        via.lock(&mut sections);
                    }
                    (None, sections, None)
                }
            };
            let editing = editing.as_ref().map(|(key, title, deletable)| Editing {
                key,
                title,
                deletable: *deletable,
            });
            let (template, mut data) = form_data(state, visit, resource, sections, editing, &back, dialog)?;
            if key.is_some() {
                limit_form(state, visit, request, resource, &mut data).await?;
            }
            if !dialog {
                let which = if key.is_some() {
                    crate::screen::Which::Edit
                } else {
                    crate::screen::Which::Create
                };
                place_blocks(state, visit, resource, (which, record.as_ref()), request, &mut data).await?;
            }
            if let Some(picking) = picking {
                data["picking"] = picking.view();
            }
            if let Some(via) = via {
                data["via"] = Value::from(via.via.clone());
            }
            Ok(view(template, data)
                .with_errors(errors)
                .with_input(request)
                .with_status(StatusCode::UNPROCESSABLE_ENTITY)
                .into_response())
        }
        (Saved::Invalid(errors), _) => Err(ValidationError::Invalid(errors).into()),
        (Saved::Done(_, Some(picked)), Some(picking)) => {
            let message = if key.is_some() { "Saved" } else { "Created" };
            let notice = Notice::new(Color::Success, state.0.i18n.get(&visit.lang, message, &[]));
            if script {
                // The form under the dialog picks the record, as it is now; the dialog closes.
                let trigger = serde_json::json!({
                    "navis:picked": { "field": picking.field, "value": picked.key, "title": picked.title, "edit": picked.edit },
                    "navis:notify": { "notifications": [notice.view(shell::close_after(&state.0))] },
                });
                return Ok(
                    ().into_response()
                        .with_header("hx-trigger", header_json(&trigger))
                        .with_header("hx-reswap", "none"),
                );
            }
            request.session()?.flash(NOTICES_KEY, vec![notice]);
            Ok(Redirect::to(picking.picked(&picked.key)).into_response())
        }
        (Saved::Done(saved, _), _) => {
            let message = if key.is_some() { "Saved" } else { "Created" };
            let notice = Notice::new(Color::Success, state.0.i18n.get(&visit.lang, message, &[]));
            let another =
                key.is_none() && sent.another.is_some() && state.0.create_another && resource.creates_another();
            if another && dialog {
                // The empty form in place of the one sent, and the notice right away.
                let sections = resource.new_form(request, reader(state, visit)).await?;
                let form = form_view(state, visit, resource, sections, None, &back, true)?;
                let trigger = serde_json::json!({ "navis:notify": { "notifications": [notice.view(shell::close_after(&state.0))] } });
                return Ok(form.into_response().with_header("hx-trigger", header_json(&trigger)));
            }
            request.session()?.flash(NOTICES_KEY, vec![notice]);
            let next = if another {
                let table = state.0.url(&format!("/{}", resource.info().slug));
                format!("{table}/create?back={}", crate::table::list::encode(&back))
            } else {
                after_save(state, resource, request, &saved, key.is_some())
                    .await?
                    .unwrap_or(back)
            };
            if script {
                // A drawer or a window leaves the table under it where it was; a form on its own
                // page opens the table from its top, as the browser opens a page, not scrolled as
                // far down as the form was.
                let swap = if dialog {
                    "morph:innerHTML"
                } else {
                    "morph:innerHTML show:window:top"
                };
                let location = serde_json::json!({ "path": next, "target": "body", "swap": swap });
                return Ok(().into_response().with_header("hx-location", header_json(&location)));
            }
            Ok(Redirect::to(next).into_response())
        }
    }
}

/// Where a form goes once the record with key `saved` is saved, as the form or else the panel
/// says: `None` for back where it came from, which is also where it goes when the record has no
/// page of its own the user may open, or the user may not change it.
async fn after_save(
    state: &State,
    resource: &dyn AnyResource,
    request: &Request,
    saved: &str,
    editing: bool,
) -> laravel::Result<Option<String>> {
    let panel = if editing {
        state.0.after_update
    } else {
        state.0.after_create
    };
    let slug = &resource.info().slug;
    Ok(match resource.after_save(editing).unwrap_or(panel) {
        AfterSave::View if resource.may_view_record(request, saved).await? => view_url(state, slug, saved),
        AfterSave::Edit if resource.may_update(request, saved).await? => Some(edit_url(state, slug, saved)),
        _ => None,
    })
}

/// What an action's button or form sends besides the fields of what it asks: the records, the
/// table to come back to, that its question was answered (the script answers it in the panel's
/// dialog, a page without the script), and that its form was sent.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct ActionSent {
    #[serde(default)]
    records: Vec<String>,
    #[serde(default)]
    back: Option<String>,
    #[serde(default, rename = "_confirmed")]
    confirmed: Option<String>,
    #[serde(default, rename = "_run")]
    run: Option<String>,
    /// The related list the record's page, dialog or form it is sent from was opened from.
    #[serde(default, rename = "_via")]
    via: Option<String>,
}

/// `POST {panel}/{resource}/actions/{action}`: a row action on its record.
pub(crate) async fn row_action<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, action)): Params<(String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    run_action(&auth, &state, (&slug, &action), Kind::Row, split(raw).await?).await
}

/// `POST {panel}/{resource}/bulk/{action}`: a bulk action on the selected records.
pub(crate) async fn bulk_action<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, action)): Params<(String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    run_action(&auth, &state, (&slug, &action), Kind::Bulk, split(raw).await?).await
}

/// An action sent from a row, the bar of the selected rows or its own form:
///
/// - It asks something and its form wasn't sent, or it asks a question nobody answered: its
///   form, or its question, on a page of its own, or in a dialog the script opens over the table.
/// - Its form broke the input struct's rules: the form again with what is wrong, a 422.
/// - Else it runs on the records the user may run it on, and goes back to the table, or where
///   it says, with its notice; the records left out are counted in a warning. A row action on a
///   record the user may not run it on is a 403.
///
/// The action's closure takes its arguments from `parts`, the visit's context in their extensions.
async fn run_action<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    (slug, action): (&str, &str),
    kind: Kind,
    (mut parts, mut request): (Parts, Request),
) -> laravel::Result<Response> {
    let visit = match enter(auth, state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    parts.extensions.insert(crate::page::ErasedPage::current(&request)?);
    let resource = resource_of(state, &visit, slug)?;
    let Some(info) = resource.action(kind, action) else {
        return Err(laravel::abort(404));
    };
    let typed = as_the_input_struct_reads_it(&mut request, &resource.action_shapes(kind, action), &state.0.timezone);
    let sent: ActionSent = request.validate().await?;
    // Sent from a related list without delete, or from a page opened from one, nothing that
    // deletes runs.
    if info.deletes {
        let via = sent_via(state, sent.via.as_deref(), sent.back.as_deref());
        let limits = relation_limits(state, &visit, &request, resource.as_ref(), via.as_deref()).await?;
        if limits.is_some_and(|limits| !limits.delete) {
            return Err(laravel::abort(403));
        }
    }
    // A row action run from a record's own form comes back to that form's page.
    let table = state.0.url(&format!("/{slug}"));
    let back = match sent.back.as_deref().map(local_part) {
        Some(page) if kind == Kind::Row && any_record_page_key(state, &table, page).is_some() => page.to_owned(),
        _ => back_to(state, resource.as_ref(), sent.back.as_deref()),
    };
    let mut keys = sent.records;
    // Each record once, however often it was sent.
    let mut seen = std::collections::HashSet::new();
    keys.retain(|key| seen.insert(key.clone()));
    if kind == Kind::Row {
        keys.truncate(1);
    }
    if keys.is_empty() {
        return Ok(Redirect::to(back).into_response());
    }
    let limit = resource.bulk_limit();
    if keys.len() > limit {
        let count = i64::try_from(limit).unwrap_or(i64::MAX);
        let notice = Notice::new(
            Color::Warning,
            state.0.i18n.choice(
                &visit.lang,
                "Nothing was done: select at most one record at a time.|Nothing was done: select at most :count records at a time.",
                count,
                &[],
            ),
        );
        return back_with(&state.0, &request, vec![notice], back);
    }
    let shown = ShownAction {
        kind,
        slug: action,
        info: &info,
        back: &back,
    };
    let asks_first = if info.asks {
        sent.run.is_none()
    } else {
        info.confirm.is_some() && sent.confirmed.is_none()
    };
    if asks_first {
        let Some(page) = resource
            .action_page(&request, kind, action, &keys, reader(state, &visit))
            .await?
        else {
            return Err(laravel::abort(404));
        };
        if page.keys.is_empty() {
            // Nothing to ask about: a row's record is gone or not the user's to run it on; of
            // the selected rows, the table says why none is left.
            if kind == Kind::Row {
                return Err(laravel::abort(if page.gone > 0 { 404 } else { 403 }));
            }
            return back_with(
                &state.0,
                &request,
                left_out(state, &visit.lang, page.refused, page.gone),
                back,
            );
        }
        let view = action_view(state, &visit, resource.as_ref(), &shown, page, &request)?;
        return Ok(into_overlay(view.into_response(), &request));
    }
    if let Some(key) = keys.first().filter(|_| info.replicate) {
        // The form for a new record, filled from the record; it asks again who may.
        let mut query = form_urlencoded::Serializer::new(String::new());
        query.append_pair("replicate", key);
        query.append_pair("back", &back);
        let form = format!("{table}/create?{}", query.finish());
        return Ok(open_form(&request, resource.place(false), form));
    }
    match resource.run_action((&request, parts), kind, action, &keys).await? {
        Ran::Invalid(errors) => {
            typed.put_back(&mut request);
            let page = resource
                .action_page(&request, kind, action, &keys, reader(state, &visit))
                .await?
                .filter(|page| !page.keys.is_empty())
                .ok_or_else(|| laravel::abort(404))?;
            let labels: Vec<(&str, String)> = page
                .sections
                .iter()
                .flat_map(|section| &section.fields)
                .map(|field| (field.name, field.label.clone()))
                .collect();
            let errors = crate::i18n::relabel(errors, &labels, &state.0.i18n, &visit.lang);
            let view = action_view(state, &visit, resource.as_ref(), &shown, page, &request)?;
            Ok(view
                .with_errors(errors)
                .with_input(&request)
                .with_status(StatusCode::UNPROCESSABLE_ENTITY)
                .into_response())
        }
        // A row's one record: gone is a 404, not the user's to run it on a 403.
        Ran::Done { ran: 0, gone, .. } if gone > 0 && kind == Kind::Row => Err(laravel::abort(404)),
        Ran::Done { ran: 0, refused, .. } if refused > 0 && kind == Kind::Row => Err(laravel::abort(403)),
        Ran::Done {
            done, refused, gone, ..
        } => {
            let mut notices = Vec::new();
            if let Some(notice) = &done.notice {
                notices.push(shown_notice(state, &visit.lang, notice));
            }
            notices.extend(left_out(state, &visit.lang, refused, gone));
            let next = match done.redirect {
                Some(next) => next,
                None => off_gone_record(state, resource.as_ref(), &request, &keys, back).await?,
            };
            back_with(&state.0, &request, notices, next)
        }
    }
}

/// Goes on to a resource's form at `url`: its page, or, when the script asked and the form opens
/// in a dialog, the dialog over the page the request came from.
fn open_form(request: &Request, place: Place, url: String) -> Response {
    if request.header("hx-request") != Some("true") {
        return Redirect::to(url).into_response();
    }
    let location = match place {
        Place::Page => serde_json::json!({ "path": url, "target": "body", "swap": "morph:innerHTML" }),
        Place::Modal | Place::Drawer => {
            serde_json::json!({ "path": url, "target": "#nv-overlay", "swap": "innerHTML", "push": "false" })
        }
    };
    ().into_response().with_header("hx-location", header_json(&location))
}

/// Where an action goes back to, `back`, unless that is the own page or the edit page of one of
/// the records it ran on and the user no longer sees that record, as it was deleted or left
/// their scope: then the table that page was opened from, or the plain table.
async fn off_gone_record(
    state: &State,
    resource: &dyn AnyResource,
    request: &Request,
    keys: &[String],
    back: String,
) -> laravel::Result<String> {
    let table = state.0.url(&format!("/{}", resource.info().slug));
    let Some(page_key) = any_record_page_key(state, &table, local_part(&back)) else {
        return Ok(back);
    };
    let Some(key) = keys
        .iter()
        .find(|key| crate::table::list::encode_segment(key) == page_key)
    else {
        return Ok(back);
    };
    if resource.sees(request, key).await? {
        return Ok(back);
    }
    let opened_from = back_to(state, resource, back_of(local_part(&back)).as_deref());
    if any_record_page_key(state, &table, &opened_from) == Some(page_key) {
        return Ok(table);
    }
    Ok(opened_from)
}

/// An action's notice in the user's language.
fn shown_notice(state: &State, lang: &str, notice: &crate::Notice) -> Notice {
    crate::shell::translated(&state.0, lang, notice.stored())
}

/// What a bulk action says about the selected records it didn't run on: those the user may not
/// run it on, and those gone, such as deleted by someone else meanwhile.
fn left_out(state: &State, lang: &str, refused: u64, gone: u64) -> Vec<Notice> {
    let warning = |text: &str, count: u64| {
        let count = i64::try_from(count).unwrap_or(i64::MAX);
        Notice::new(Color::Warning, state.0.i18n.choice(lang, text, count, &[]))
    };
    let mut notices = Vec::new();
    if refused > 0 {
        notices.push(warning(
            "One selected record was left out: you may not do this with it.|:count selected records were left out: you may not do this with them.",
            refused,
        ));
    }
    if gone > 0 {
        notices.push(warning(
            "One selected record is gone: someone may have deleted it.|:count selected records are gone: someone may have deleted them.",
            gone,
        ));
    }
    notices
}

/// Goes on to `next`, usually the table the action was run from, showing `notices` there: with
/// the script the page comes back in place, the table refreshed and any dialog gone. An action
/// of a related list under a record's form, which names its list (`Navis-List`), brings back
/// that list alone, so the form above it keeps what is typed, and its notices come with the
/// answer.
fn back_with(
    settings: &crate::panel::Settings,
    request: &Request,
    mut notices: Vec<Notice>,
    next: String,
) -> laravel::Result<Response> {
    // Notices sent with `Notice::send` during the request go along.
    let lang = shell::language(settings, request);
    notices.extend(
        crate::action::take_sent()
            .into_iter()
            .map(|notice| shell::translated(settings, &lang, notice)),
    );
    let close_after = shell::close_after(settings);
    if request.header("hx-request") != Some("true") {
        request.session()?.flash(NOTICES_KEY, notices);
        return Ok(Redirect::to(next).into_response());
    }
    if let Some(list) = request.header("navis-list").filter(|list| is_related_list(list)) {
        let id = format!("#{list}");
        let location = serde_json::json!({ "path": next, "target": id, "select": id, "swap": "morph:outerHTML" });
        let response = ().into_response().with_header("hx-location", header_json(&location));
        if notices.is_empty() {
            return Ok(response);
        }
        let views: Vec<Value> = notices.iter().map(|notice| notice.view(close_after)).collect();
        let trigger = serde_json::json!({ "navis:notify": { "notifications": views } });
        return Ok(response.with_header("hx-trigger", header_json(&trigger)));
    }
    request.session()?.flash(NOTICES_KEY, notices);
    let location = serde_json::json!({ "path": next, "target": "body", "swap": "morph:innerHTML" });
    Ok(().into_response().with_header("hx-location", header_json(&location)))
}

/// Whether `id` is the id of a related list under a record's form: `nv-related-` and the
/// relation's name.
fn is_related_list(id: &str) -> bool {
    id.strip_prefix("nv-related-").is_some_and(|name| {
        !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    })
}

/// An action as its page or dialog shows it.
struct ShownAction<'a> {
    kind: Kind,
    slug: &'a str,
    info: &'a ActionInfo,
    /// The table to come back to.
    back: &'a str,
}

/// An action's answer that the script opens as a dialog over the table, when the script asked
/// from a row or the bar of the selected rows: those forms send their answer to the overlay. A
/// form already in its dialog gets it in place.
fn into_overlay(response: Response, request: &Request) -> Response {
    if request.header("hx-request") != Some("true") || request.header("hx-target") == Some("nv-action-form") {
        return response;
    }
    response
        .with_header("HX-Retarget", "#nv-overlay")
        .with_header("HX-Reswap", "innerHTML")
}

/// An action's page, or its dialog when the script asked: its question, the records it runs
/// on, and its form.
fn action_view<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    shown: &ShownAction<'_>,
    page: ActionPage,
    request: &Request,
) -> laravel::Result<View> {
    let i18n = &state.0.i18n;
    let lang = visit.lang.as_str();
    let info = resource.info();
    let table = state.0.url(&format!("/{}", info.slug));
    let label = i18n.get(lang, &shown.info.label, &[]);
    let count = i64::try_from(page.keys.len()).unwrap_or(i64::MAX);
    let single = page.titles.first().filter(|_| shown.kind == Kind::Row).cloned();
    let mut args = vec![
        ("label", info.label(i18n, lang).to_lowercase()),
        ("plural", info.plural(i18n, lang).to_lowercase()),
    ];
    if let Some(title) = &single {
        args.push(("title", title.clone()));
    }
    let question = shown
        .info
        .confirm
        .as_deref()
        .map(|question| i18n.choice(lang, question, count, &args));
    // What it runs on: the record, unless the question names it, or how many are selected.
    let subject = match single {
        Some(_) if question.is_some() => None,
        Some(title) => Some(title),
        None => Some(i18n.choice(lang, "1 record selected|:count records selected", count, &[])),
    };
    let dialog = request.header("hx-request") == Some("true");
    let mut data = if dialog {
        serde_json::json!({
            "lang": visit.lang,
            "title": label,
            // What the calendar beside a date field needs.
            "first_day": shell::first_day(&state.0, &visit.lang),
            "time_zone": shell::time_zone(&state.0),
            "form_columns": state.0.form_columns.count(),
            "chip_values": state.0.chip_values,
        })
    } else {
        let current = format!("/{}", info.slug);
        let mut data = shell::context(
            &state.0,
            &visit.visitor(),
            &Page {
                title: label.clone(),
                current: &current,
            },
        );
        let plural = info.plural(i18n, lang);
        data["breadcrumbs"] = serde_json::json!([
            { "label": plural, "url": table },
            { "label": label, "url": null },
        ]);
        data["back"] = serde_json::json!({ "label": plural, "url": shown.back });
        data
    };
    data["action"] = Value::from(format!("{table}/{}/{}", shown.kind.path(), shown.slug));
    let explain = shown
        .info
        .explain
        .as_deref()
        .filter(|_| question.is_some())
        .map(|text| i18n.get(lang, text, &[]));
    data["question"] = serde_json::to_value(question)?;
    data["explain"] = serde_json::to_value(explain)?;
    data["subject"] = serde_json::to_value(subject)?;
    data["records"] = serde_json::to_value(&page.keys)?;
    data["sections"] = serde_json::to_value(page.sections)?;
    data["asks"] = Value::from(shown.info.asks);
    data["color"] = Value::from(shown.info.color.as_str());
    data["back_url"] = Value::from(shown.back);
    data["in_dialog"] = Value::from(dialog);
    let (click_away, unsaved) = shown.info.guards;
    data["click_away"] = Value::from(click_away.unwrap_or(state.0.close_on_click_away));
    data["warn_unsaved"] = Value::from(unsaved.unwrap_or(state.0.warn_unsaved));
    let template = if dialog {
        "navis::resources.action-dialog"
    } else {
        "navis::resources.action"
    };
    Ok(view(template, data))
}

/// `GET {panel}/login`: the sign-in form. Someone already signed in goes to the dashboard.
pub(crate) async fn show_login<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    if auth.user().await?.is_some_and(|user| user.can_access_panel()) {
        return Ok(Redirect::to(state.0.url("/")).into_response());
    }
    let lang = shell::language(&state.0, &request);
    let title = state.0.i18n.get(&lang, "Please sign in", &[]);
    let page = Page {
        title,
        current: "/login",
    };
    let visitor = Visitor::<U> {
        lang: &lang,
        look: shell::look(&state.0, &request),
        user: None,
        resources: &[],
        pages: &[],
        notices: &[],
        badges: &BTreeMap::new(),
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
    let home = state.0.url("/");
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

/// Whether `local`, a path with an optional query, is a page of the panel at `path`. Never one
/// with a backslash or a control character: browsers read `/\host` as `//host`, another site.
fn inside_panel(local: &str, path: &str) -> bool {
    !local.contains("://")
        && !local.starts_with("//")
        && !local.contains('\\')
        && !local.chars().any(char::is_control)
        && (local == path || local.starts_with(&format!("{path}/")) || local.starts_with(&format!("{path}?")))
}

/// Back to the page a form of the panel's own was sent from, such as the user menu's or the
/// column manager's: the page the browser says it came from, when it is the panel's; else the
/// panel's home. Never to another site, whatever the browser sends.
fn back_in_panel(state: &State, request: &Request) -> Redirect {
    let home = state.0.url("/");
    let back = request
        .header("referer")
        .map(local_part)
        .filter(|local| inside_panel(local, &state.0.path))
        .map_or(home, str::to_owned);
    Redirect::to(back)
}

/// `POST {panel}/logout`: signs out and shows the sign-in page.
pub(crate) async fn logout<U: PanelUser>(auth: Auth<U>, state: Inject<State>) -> laravel::Result<Redirect> {
    auth.logout().await?;
    Ok(Redirect::to(state.0.url("/login")))
}

/// What a markdown field sends for its preview.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct MarkdownText {
    #[serde(default)]
    #[validate(max_length(200_000))]
    text: String,
}

/// `POST {panel}/markdown`: what a markdown field's text looks like, as safe HTML.
pub(crate) async fn markdown<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    if let Err(response) = enter(&auth, &state, &request).await? {
        return Ok(response);
    }
    let sent: MarkdownText = request.validate().await?;
    Ok(laravel::view::Html::raw(crate::markdown::to_html(&sent.text)).into_response())
}

/// What the column manager sends: the user's choice as JSON, or nothing to forget it. Sent
/// without the script, it is a form: the columns ticked (`shown`) among those it offers to hide,
/// the groups ticked among those with a box, an entry to move (`up` or `down`), or `reset`.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct ColumnChoices {
    #[validate(max_length(2000))]
    choices: Option<String>,
    #[serde(default)]
    shown: Vec<String>,
    #[serde(default)]
    offered: Vec<String>,
    #[serde(default)]
    groups: Vec<String>,
    #[serde(default)]
    offered_groups: Vec<String>,
    up: Option<String>,
    down: Option<String>,
    reset: Option<String>,
}

/// `POST {panel}/columns/{resource}`: keeps what the user chose in the table's column manager,
/// for this browser, in a cookie the table's page reads.
pub(crate) async fn columns<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params(slug): Params<String>,
    input: ValidRequest<ColumnChoices>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let name = columns::cookie_name(&resource.info().slug);
    let forget = Cookie::new(name.clone(), "").path(state.0.cookie_path());
    if form.reset.is_some() {
        return Ok(back_in_panel(&state, &request).into_response().without_cookie(forget));
    }
    let sent = columns::Sent {
        offered: form.offered,
        shown: form.shown,
        offered_groups: form.offered_groups,
        groups: form.groups,
        up: form.up,
        down: form.down,
    };
    if !sent.offered.is_empty() || !sent.offered_groups.is_empty() || sent.up.is_some() || sent.down.is_some() {
        // The form without the script: the choice kept so far, changed as the form says.
        let kept = Choices::parse(request.cookie(&name).as_deref());
        let choices = resource.choose_columns(&kept, &sent).await?;
        let kept = serde_json::to_string(&choices)?;
        let back = back_in_panel(&state, &request).into_response();
        if kept.len() > columns::LONGEST {
            return Ok(back);
        }
        return Ok(back.with_cookie(Cookie::new(name, kept).path(state.0.cookie_path()).forever()));
    }
    let choices = Choices::parse(form.choices.as_deref());
    let response = Response::new("").with_status(StatusCode::NO_CONTENT);
    if choices == Choices::default() {
        return Ok(response.without_cookie(forget));
    }
    let kept = serde_json::to_string(&choices)?;
    Ok(response.with_cookie(Cookie::new(name, kept).path(state.0.cookie_path()).forever()))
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
    Ok(back_in_panel(&state, &request))
}

/// What the theme buttons in the user menu send.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct PickTheme {
    #[validate(required, max_length(16))]
    theme: String,
}

/// `POST {panel}/theme`: remembers the theme for this browser.
pub(crate) async fn theme(state: Inject<State>, input: ValidRequest<PickTheme>) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let picked = Theme::parse(&form.theme).filter(|_| state.0.theme_switch);
    Ok(remember_look(&state, &request, THEME_COOKIE, picked.map(Theme::as_str)))
}

/// What the density buttons in the user menu send.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct PickDensity {
    #[validate(required, max_length(16))]
    density: String,
}

/// `POST {panel}/density`: remembers the density for this browser.
pub(crate) async fn density(state: Inject<State>, input: ValidRequest<PickDensity>) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let picked = Density::parse(&form.density).filter(|_| state.0.density_switch);
    Ok(remember_look(
        &state,
        &request,
        DENSITY_COOKIE,
        picked.map(Density::as_str),
    ))
}

/// Keeps a pick of the user menu in the cookie `name`, which the next page is drawn by. The
/// script, which already shows the pick, gets nothing back; a form sent without it goes back to
/// its page. A pick the panel doesn't offer changes nothing.
fn remember_look(state: &State, request: &Request, name: &str, picked: Option<&str>) -> Response {
    let response = if request.header("x-requested-with") == Some("XMLHttpRequest") {
        Response::new("").with_status(StatusCode::NO_CONTENT)
    } else {
        back_in_panel(state, request).into_response()
    };
    match picked {
        Some(value) => response.with_cookie(Cookie::new(name, value).path(state.0.cookie_path()).forever()),
        None => response,
    }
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
        // A panel at the root of its host takes every local address, and still no other host.
        assert!(inside_panel("/products?page=2", ""));
        assert!(inside_panel("/", ""));
        assert!(!inside_panel("//evil.example/x", ""));
        assert!(!inside_panel("https://evil.example/x", ""));
        // Browsers read `/\` as `//`.
        assert!(!inside_panel("/\\evil.example", ""));
        assert!(!inside_panel("/\\/evil.example", ""));
        assert!(!inside_panel("/admin/\\evil", "/admin"));
        assert!(!inside_panel("/\tevil.example", ""));
    }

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

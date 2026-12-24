//! A resource's table, its CSV export and the columns a user picks for it.

use super::*;
use crate::table::list::VIEW;

/// `GET {panel}/{resource}`: a resource's table, in the state the address asks for.
pub(crate) async fn list<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address(slug): Address<String>,
    Query(params): Query<ListParams>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let asked = ListState::parse(&params, request.uri().query());
    // What the user chose for the list goes before what they left it at.
    if let Some(view) = opened_with_view(&auth, &state, &request, &slug, &asked).await? {
        return Ok(view);
    }
    if let Some(left) = reopened(&auth, &state, &request, &slug, &asked).await? {
        return Ok(left);
    }
    let visit = match enter_page(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    if let Some(page) = state.0.pages.get(&slug) {
        return own_page(&state, visit, (&slug, None), page, (parts, &request)).await;
    }
    let resource = resource_of(&state, &visit, &slug)?;
    let info = resource.info();
    let (label, plural) = (
        info.label(&state.0.i18n, &visit.lang),
        info.plural(&state.0.i18n, &visit.lang),
    );
    let url = state.0.url(&format!("/{}", info.slug));
    let choices = columns_now(&request, &info.slug, &asked);
    let views = views_for(&state, &visit, &request, resource.as_ref()).await;
    let cx = ViewContext {
        opens_with_view: opens_with_view(&visit, views.as_deref().unwrap_or_default())?,
        ..visit.table_context(&state, &url, &plural, &choices)
    };
    let table = resource.list(&request, &asked, &cx).await?;
    remember(
        &visit,
        &request,
        resource.remembers(state.0.remember_lists),
        (&url, &table),
    )?;

    let current = format!("/{}", info.slug);
    let page = Page {
        title: plural.clone(),
        current: &current,
    };
    let mut data = shell::context(&state.0, &visit.visitor(), &page);
    data["table"] = serde_json::to_value(table)?;
    crate::table::list::place_row_actions(&mut data["table"]);
    data["list_url"] = Value::from(url);
    let columns_url = state.0.url(&format!("/columns/{}", info.slug));
    data["columns_url"] = Value::from(match asked.view {
        Some(view) => format!("{columns_url}?{VIEW}={view}"),
        None => columns_url,
    });
    data["slug"] = Value::from(info.slug.as_str());
    data["plural_lower"] = Value::from(plural.to_lowercase());
    data["singular_lower"] = Value::from(label.to_lowercase());
    data["edit_in"] = Value::from(resource.place(true).as_str());
    data["view_in"] = Value::from(view_place(&state, resource.as_ref()).as_str());
    let may_create = resource.may_create(&request).await?;
    if !refusal::is_plain(&may_create) {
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
            "refused": why(&state, &visit.lang, &may_create),
        });
    }
    if resource
        .import()
        .is_some_and(|import| !import.adds || may_create.allowed())
    {
        data["import_url"] = Value::from(format!("{}/_import", data["list_url"].as_str().unwrap_or_default()));
    }
    if data["table"]["empty"]["first"] == true {
        // Under the words of an empty list, what the page's header and toolbar offer.
        data["table"]["empty"]["create"] = data["header_action"].clone();
        data["table"]["empty"]["import"] = data["import_url"].clone();
    }
    // The address the table is shown at, as the table writes it: a filter's form sends a range
    // as two fields, which the address bar shouldn't keep.
    let here = data["table"]["here_url"].as_str().unwrap_or_default().to_owned();
    data["views"] = match &views {
        Some(views) => views_menu(&state, &visit, &request, (&slug, &here), views)?,
        None => Value::Null,
    };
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
pub(super) fn fetches_options(request: &Request) -> bool {
    request.header(crate::resource::OPTIONS_HEADER).is_some()
}

/// `GET {panel}/{resource}/export`: the table at the state the address asks for, as CSV, for
/// whoever may see the table, when it offers that.
pub(crate) async fn export<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address(slug): Address<String>,
    Query(params): Query<ListParams>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    if let Some(page) = state.0.pages.get(&slug) {
        return export_rows(&state, &visit, (&slug, None, page), (parts, &request)).await;
    }
    let resource = resource_of(&state, &visit, &slug)?;
    let list = ListState::parse(&params, request.uri().query());
    csv_of(&state, &visit, &request, resource.as_ref(), &list, None).await
}

/// The table of `resource` at the state `list`, or of it only the records of `keys`, as CSV; a 404
/// when it isn't offered for download.
pub(super) async fn csv_of<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    resource: &dyn AnyResource,
    list: &ListState,
    keys: Option<&[String]>,
) -> laravel::Result<Response> {
    let info = resource.info();
    let plural = info.plural(&state.0.i18n, &visit.lang);
    let url = state.0.url(&format!("/{}", info.slug));
    let choices = columns_now(request, &info.slug, list);
    let cx = visit.table_context(state, &url, &plural, &choices);
    match resource.export(request, list, keys, &cx).await? {
        Some(download) => Ok(download.into_response()),
        None => Err(laravel::abort(404)),
    }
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

/// `POST {panel}/columns/{resource}`: keeps what the user chose in the table's column manager, of
/// a resource's table or of a `TableData`'s by its name,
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
    // A resource's table, or the table of a `TableData` by its name, which no resource has.
    let rows = match state.0.data_tables.get(&slug) {
        Some(table) => Some(Arc::clone(table)),
        None => {
            resource_of(&state, &visit, &slug)?;
            None
        }
    };
    // The address of the list's column manager says when a view is open.
    let in_view = query_param(&request, VIEW).is_some();
    let name = columns_cookie(&slug, in_view);
    if form.reset.is_some() {
        let back = back_in_panel(&state, &request).into_response();
        return Ok(with_columns(back, &state, (&slug, in_view), None));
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
        let choices = match &rows {
            Some(table) => table.choose_columns(&request, &kept, &sent)?,
            None => {
                resource_of(&state, &visit, &slug)?
                    .choose_columns(&request, &kept, &sent)
                    .await?
            }
        };
        let kept = serde_json::to_string(&choices)?;
        let back = back_in_panel(&state, &request).into_response();
        if kept.len() > columns::LONGEST {
            return Ok(back);
        }
        return Ok(with_columns(back, &state, (&slug, in_view), Some(kept)));
    }
    let choices = Choices::parse(form.choices.as_deref());
    let response = Response::new("").with_status(StatusCode::NO_CONTENT);
    Ok(with_columns(
        response,
        &state,
        (&slug, in_view),
        kept_columns(&choices)?,
    ))
}

/// The columns chosen for a list as they are kept; `None` for the table's own.
pub(super) fn kept_columns(choices: &Choices) -> laravel::Result<Option<String>> {
    if *choices == Choices::default() {
        return Ok(None);
    }
    Ok(Some(serde_json::to_string(choices)?))
}

/// The cookie with the columns chosen for the list at `slug`, shown with a view or by itself.
fn columns_cookie(slug: &str, in_view: bool) -> String {
    match in_view {
        true => columns::view_cookie_name(slug),
        false => columns::cookie_name(slug),
    }
}

/// The columns chosen for the list at `slug` in the state `shown`.
pub(super) fn columns_now(request: &Request, slug: &str, shown: &ListState) -> Choices {
    Choices::parse(request.cookie(&columns_cookie(slug, shown.view.is_some())).as_deref())
}

/// `response`, after which the list at `slug`, shown with a view or by itself, has the columns `kept`.
pub(super) fn with_columns(
    response: Response,
    state: &State,
    (slug, in_view): (&str, bool),
    kept: Option<String>,
) -> Response {
    let cookie = |value: String| Cookie::new(columns_cookie(slug, in_view), value).path(state.0.cookie_path());
    match kept {
        Some(kept) => response.with_cookie(cookie(kept).forever()),
        None => response.without_cookie(cookie(String::new())),
    }
}

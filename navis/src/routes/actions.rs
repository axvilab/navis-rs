//! Row and bulk actions: their forms, their run and what the user sees after.

use super::*;

/// What an action's button or form sends besides the fields of what it asks: the records, the
/// table to come back to, that its question was answered (the script answers it in the panel's
/// dialog, a page without the script), and that its form was sent.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct ActionSent {
    #[serde(default)]
    pub(super) records: Vec<String>,
    #[serde(default)]
    pub(super) back: Option<String>,
    /// In place of the records: every one its list matches, as many as the user was shown.
    #[serde(default, rename = "_all")]
    pub(super) all: Option<String>,
    /// The address of the list it is sent from, with its state.
    #[serde(default, rename = "_list")]
    pub(super) list: Option<String>,
    #[serde(default, rename = "_confirmed")]
    confirmed: Option<String>,
    #[serde(default, rename = "_run")]
    run: Option<String>,
    /// The related list the record's page, dialog or form it is sent from was opened from.
    #[serde(default, rename = "_via")]
    via: Option<String>,
    /// Sent by a button of a notice or of a page of blocks ([`crate::block::Button::action`]),
    /// which may have stood there while the record changed.
    #[serde(default, rename = "_button")]
    button: Option<String>,
    /// Sent by the action's form on a page of its own, which its answer goes back into.
    #[serde(default, rename = "_page")]
    page: Option<String>,
}

impl ActionSent {
    /// What the address of an action's own page names, as [`action_address`] writes it: the
    /// records, the page to come back to, and that a button opened it.
    fn of_address(request: &Request) -> Self {
        let query = request.uri().query().unwrap_or_default();
        let records = form_urlencoded::parse(query.as_bytes())
            .filter(|(name, _)| name == "records[]")
            .map(|(_, key)| key.into_owned())
            .collect();
        Self {
            records,
            back: query_param(request, "back"),
            all: query_param(request, "_all"),
            list: query_param(request, "_list"),
            button: query_param(request, "_button"),
            confirmed: None,
            run: None,
            via: query_param(request, "_via"),
            page: None,
        }
    }
}

/// `POST {panel}/{resource}/actions/{action}`: a row action on its record.
pub(crate) async fn row_action<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, action)): Params<(String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, mut request) = split(raw).await?;
    let ran = run_action(&auth, &state, (&slug, &action), Kind::Row, (parts, &mut request)).await;
    match ran {
        Err(error) if matches!(error.status(), StatusCode::FORBIDDEN | StatusCode::NOT_FOUND) => {
            not_run(&state, &slug, &request, error).await
        }
        ran => ran,
    }
}

/// `POST {panel}/{resource}/bulk/{action}`: a bulk action on the selected records.
pub(crate) async fn bulk_action<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, action)): Params<(String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, mut request) = split(raw).await?;
    run_action(&auth, &state, (&slug, &action), Kind::Bulk, (parts, &mut request)).await
}

/// `GET {panel}/{resource}/actions/{action}`: the form of a row action on a page of its own, for
/// the record its query names, where [`Action::open_in`](crate::Action::open_in) asks for a page.
pub(crate) async fn row_action_page<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, action)): Params<(String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, mut request) = split(raw).await?;
    run_action(&auth, &state, (&slug, &action), Kind::Row, (parts, &mut request)).await
}

/// `GET {panel}/{resource}/bulk/{action}`: the same of a bulk action, for the records its query
/// names.
pub(crate) async fn bulk_action_page<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, action)): Params<(String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, mut request) = split(raw).await?;
    run_action(&auth, &state, (&slug, &action), Kind::Bulk, (parts, &mut request)).await
}

/// The longest address an action's page gets: what browsers, proxies and servers all carry.
const LONGEST_ADDRESS: usize = 4000;

/// The address of the page of the form of `shown` for these records; none when there are too many
/// of them for one.
fn action_address(path: &str, keys: &[String], shown: &ShownAction<'_>) -> Option<String> {
    let mut query = form_urlencoded::Serializer::new(String::new());
    match shown.all {
        Some(all) => {
            query.append_pair("_all", &all.count.to_string());
            query.append_pair("_list", &all.list);
        }
        None => {
            for key in keys {
                query.append_pair("records[]", key);
            }
        }
    }
    query.append_pair("back", shown.back);
    if shown.button {
        query.append_pair("_button", "1");
    }
    if let Some(via) = shown.via {
        query.append_pair("_via", via);
    }
    let address = format!("{path}?{}", query.finish());
    (address.len() <= LONGEST_ADDRESS).then_some(address)
}

/// A row action that didn't run, as its record is gone or the user may not run it on it. Sent by
/// a button of a notice or of a page, which may be older than that, without the script: back
/// where the user was, with a notice that says so. Else `error` itself, which the script shows
/// as a notice.
async fn not_run(state: &State, slug: &str, request: &Request, error: laravel::Error) -> laravel::Result<Response> {
    if request.header("hx-request") == Some("true") {
        return Err(error);
    }
    let sent: ActionSent = request.validate().await?;
    if sent.button.is_none() {
        return Err(error);
    }
    let Some(resource) = state.0.resources.get(slug) else {
        return Err(error);
    };
    let next = if resource.may_view(request).await? {
        let back = row_action_back(state, slug, request, &sent);
        off_gone_record(state, resource.as_ref(), request, &sent.records, back).await?
    } else {
        state.0.url("/")
    };
    let (title, body) = if error.status() == StatusCode::NOT_FOUND {
        ("This record is gone", "Someone may have deleted it.")
    } else {
        (
            "You may not do this",
            "The record may have changed since the button was shown.",
        )
    };
    let lang = shell::language(&state.0, request);
    let text = |key: &str| state.0.i18n.get(&lang, key, &[]);
    let mut notice = Notice::new(Color::Danger, text(title));
    notice.body = Some(text(refusal::reason_of(&error).unwrap_or(body)));
    back_with(&state.0, request, vec![notice], next).await
}

/// Where a row action goes back to: the page of the panel it names in `back`, or, for a button
/// of a notice or of a page, which names none, the page it was pressed on; else the resource's
/// table.
fn row_action_back(state: &State, slug: &str, request: &Request, sent: &ActionSent) -> String {
    let named = sent.back.as_deref().and_then(|back| panel_page(state, request, back));
    let pressed_on = || {
        let page = came_from(request).filter(|_| sent.button.is_some())?;
        panel_page(state, request, local_part(page))
    };
    named
        .or_else(pressed_on)
        .unwrap_or_else(|| state.0.url(&format!("/{slug}")))
}

/// An action sent from a row, the bar of the selected rows or its own form:
///
/// - It asks something and its form wasn't sent, or it asks a question nobody answered: its
///   form, or its question, on a page of its own, or in a dialog the script opens over the table.
///   A form that opens on a page goes on to the page's own address, whose GET only shows it.
/// - Its form broke the input struct's rules: the form again with what is wrong, a 422.
/// - Else it runs on the records the user may run it on, and goes back to the table, or where
///   it says, with its notice, which counts the records left out. A row action on a record the
///   user may not run it on is a 403.
///
/// Sent for every record its list matches, it asks again when there are more than the user saw.
///
/// The action's closure takes its arguments from `parts`, the visit's context in their extensions.
async fn run_action<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    (slug, action): (&str, &str),
    kind: Kind,
    (mut parts, request): (Parts, &mut Request),
) -> laravel::Result<Response> {
    let visit = match enter(auth, state, request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    parts.extensions.insert(crate::page::ErasedPage::current(request)?);
    let resource = resource_of(state, &visit, slug)?;
    let Some(info) = resource.action(kind, action) else {
        return Err(laravel::abort(404));
    };
    // The address of a form's own page shows it and never runs the action, whatever it carries.
    let shows_only = request.method() == Method::GET;
    if shows_only && !info.asks {
        return Err(laravel::abort(404));
    }
    let conditions = Conditions::sent(request, resource.action_conditions(kind, action)).await?;
    let typed = as_the_input_struct_reads_it(request, &resource.action_shapes(kind, action), (state, &visit.lang));
    conditions
        .hide(
            request,
            &typed,
            resource.as_ref(),
            FormSent::Action,
            reader(state, &visit),
        )
        .await?;
    let sent: ActionSent = if shows_only {
        ActionSent::of_address(request)
    } else {
        request.validate().await?
    };
    let table = state.0.url(&format!("/{slug}"));
    let back = match kind {
        Kind::Row => row_action_back(state, slug, request, &sent),
        Kind::Bulk => back_to(state, resource.as_ref(), sent.back.as_deref()),
    };
    // Sent from a related list without delete, or from a page opened from one, nothing that
    // deletes runs.
    let from = if sent.button.is_some() {
        Some(back.as_str())
    } else {
        sent.back.as_deref()
    };
    let selected = match kind {
        Kind::Row => Selected::rows(sent.records.into_iter().take(1).collect(), 1),
        Kind::Bulk => {
            let named = (sent.records, sent.all.as_deref(), sent.list.as_deref());
            selected(state, &visit, request, resource.as_ref(), named).await?
        }
    };
    let of_list = selected.all.as_ref().and_then(|all| all.via.clone());
    let via = of_list.or_else(|| sent_via(state, sent.via.as_deref(), from));
    if info.deletes && relation_limits(state, resource.as_ref(), via.as_deref()).is_some_and(|limits| !limits.delete) {
        return Err(laravel::abort(403));
    }
    if selected.too_many {
        let notice = too_many(state, &visit.lang, resource.as_ref());
        return back_with(&state.0, request, vec![notice], back).await;
    }
    let grown = selected.grown() && precognitive(request).is_none();
    let (keys, all) = (selected.keys, selected.all);
    if keys.is_empty() {
        // Chosen as all the list matches, they were there when it was shown.
        let nothing = || Notice::new(Color::Warning, state.0.i18n.get(&visit.lang, "Nothing was done", &[]));
        return back_with(&state.0, request, all.map(|_| nothing()).into_iter().collect(), back).await;
    }
    let shown = ShownAction {
        kind,
        slug: action,
        info: &info,
        back: &back,
        button: sent.button.is_some(),
        all: all.as_ref(),
        via: via.as_deref(),
        dialog: request.header("hx-request") == Some("true") && !shows_only && sent.page.is_none(),
    };
    let asks_first = if info.asks {
        sent.run.is_none()
    } else {
        grown || (info.confirm.is_some() && sent.confirmed.is_none())
    };
    if asks_first {
        let Some(page) = resource
            .action_page(request, kind, action, &keys, reader(state, &visit))
            .await?
        else {
            return Err(laravel::abort(404));
        };
        if page.keys.is_empty() {
            // Nothing to ask about: a row's record is gone or not the user's to run it on; of
            // the selected rows, the table says why none is left.
            if kind == Kind::Row {
                return Err(if page.gone > 0 {
                    laravel::abort(404)
                } else {
                    page.refused.error()
                });
            }
            let notice = outcome(state, &visit.lang, None, 0, (&page.refused, page.gone));
            return back_with(&state.0, request, notice.into_iter().collect(), back).await;
        }
        if info.asks
            && info.place == Place::Page
            && !shows_only
            && let Some(address) = action_address(&format!("{table}/{}/{action}", kind.path()), &page.keys, &shown)
        {
            return Ok(open_form(request, Place::Page, address));
        }
        let view = action_view(state, &visit, resource.as_ref(), &shown, page)?;
        let response = view.into_response();
        return Ok(if shown.dialog {
            into_overlay(response, request)
        } else {
            response
        });
    }
    if let (Some(key), Some(except)) = (keys.first(), &info.replicate) {
        // The form for a new record, filled from the record; it asks again who may.
        let mut query = form_urlencoded::Serializer::new(String::new());
        query.append_pair("replicate", key);
        if !except.is_empty() {
            query.append_pair("except", &except.join(","));
        }
        query.append_pair("back", &back);
        let form = format!("{table}/create?{}", query.finish());
        return Ok(open_form(request, resource.place(false), form));
    }
    // A closure that takes the list's record gets it, with the records it runs on in that list.
    let handler = (resource.as_ref(), Handler::Action(kind, action));
    if let Some(parent) = parent_of(state, &visit, request, handler, (via.as_deref(), &keys)).await? {
        parts.extensions.insert(parent);
    }
    // A row action's form started from its record.
    if let (Kind::Row, true, Some(key)) = (kind, info.asks, keys.first()) {
        let times = resource
            .exact_times(request, key, Some(action), reader(state, &visit))
            .await?;
        with_exact_times(request, &typed, times);
    }
    let waits = resource.action_waits(kind, action);
    let ran = match (typed.refused(), precognitive(request)) {
        (errors, Some(only)) => {
            // Nothing wrong so far: the next step opens; else the form comes back with what is.
            match resource
                .action_precognition(request, (kind, action), &keys, errors, &only)
                .await?
            {
                Some(errors) => Ran::Invalid(errors),
                None => return Ok(precognition_success()),
            }
        }
        (Some(errors), None) => Ran::Invalid(errors),
        // The form again, as it was filled in, with how many there are now.
        (None, None) if grown => Ran::Invalid(InvalidInput::new()),
        (None, None) => match refused_choices(&waits, request, reader(state, &visit)).await? {
            Some(errors) => Ran::Invalid(errors),
            None => resource.run_action((request, parts), kind, action, &keys).await?,
        },
    };
    match ran {
        Ran::Invalid(errors) => {
            typed.put_back(request);
            let values = if waits.is_empty() {
                None
            } else {
                Some(sent_values(request).await?)
            };
            let reader = Reader {
                sent: values.as_ref(),
                ..reader(state, &visit)
            };
            let page = resource
                .action_page(request, kind, action, &keys, reader)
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
            let view = action_view(state, &visit, resource.as_ref(), &shown, page)?;
            Ok(view
                .with_errors(errors)
                .with_input(request)
                .with_status(StatusCode::UNPROCESSABLE_ENTITY)
                .into_response())
        }
        // A row's one record: gone is a 404, not the user's to run it on a 403.
        Ran::Done { ran: 0, gone, .. } if gone > 0 && kind == Kind::Row => Err(laravel::abort(404)),
        Ran::Done { ran: 0, refused, .. } if refused.count > 0 && kind == Kind::Row => Err(refused.error()),
        Ran::Done {
            done,
            ran,
            refused,
            gone,
        } => {
            let own = done.notice.as_ref();
            let own = own.map(|notice| shown_notice(state, &visit.lang, notice));
            let notice = outcome(state, &visit.lang, own, ran, (&refused, gone));
            let next = match done.redirect {
                Some(next) => next,
                None => off_gone_record(state, resource.as_ref(), request, &keys, back).await?,
            };
            back_with(&state.0, request, notice.into_iter().collect(), next).await
        }
    }
}

/// `POST {panel}/{resource}/actions/{action}/fields/{field}/_options`: see [`action_options`].
pub(crate) async fn row_action_options<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, action, field)): Params<(String, String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    action_options(&auth, &state, (&slug, &action, &field), Kind::Row, request).await
}

/// `POST {panel}/{resource}/bulk/{action}/fields/{field}/_options`: the same for a bulk action.
pub(crate) async fn bulk_action_options<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, action, field)): Params<(String, String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    action_options(&auth, &state, (&slug, &action, &field), Kind::Bulk, request).await
}

/// What the fields of an action's form offer once the field `field` waits for holds another
/// value: the script gets those fields drawn again, a page without it the whole form with what
/// was typed. Nothing runs.
async fn action_options<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    (slug, action, field): (&str, &str, &str),
    kind: Kind,
    mut request: Request,
) -> laravel::Result<Response> {
    let script = request.header("hx-request") == Some("true");
    let entered = if script {
        enter_quietly(auth, state, &request).await?
    } else {
        enter(auth, state, &request).await?
    };
    let visit = match entered {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(state, &visit, slug)?;
    let waits = resource.action_waits(kind, action);
    let info = resource.action(kind, action);
    let Some(info) = info.filter(|_| waits.iter().any(|wait| wait.field == field)) else {
        return Err(laravel::abort(404));
    };
    as_lists(&mut request, resource.action_shapes(kind, action).lists);
    if script {
        with_empty(&mut request, &waits);
    }
    let sent: ActionSent = request.validate().await?;
    let named = match kind {
        Kind::Row => (sent.records.clone(), None, None),
        Kind::Bulk => (sent.records.clone(), sent.all.as_deref(), sent.list.as_deref()),
    };
    let selected = selected(state, &visit, &request, resource.as_ref(), named).await?;
    if selected.too_many {
        return Err(laravel::abort(422));
    }
    let values = sent_values(&mut request).await?;
    let reader = Reader {
        sent: Some(&values),
        ..reader(state, &visit)
    };
    let page = resource
        .action_page(&request, kind, action, &selected.keys, reader)
        .await?
        .filter(|page| !page.keys.is_empty())
        .ok_or_else(|| laravel::abort(404))?;
    let address = state.0.url(&format!("/{slug}/{}/{action}", kind.path()));
    if script {
        return drawn_options(state, &visit, page.sections, (&waits, field), address, request);
    }
    let back = match kind {
        Kind::Row => row_action_back(state, slug, &request, &sent),
        Kind::Bulk => back_to(state, resource.as_ref(), sent.back.as_deref()),
    };
    let shown = ShownAction {
        kind,
        slug: action,
        info: &info,
        back: &back,
        button: sent.button.is_some(),
        all: selected.all.as_ref(),
        via: sent.via.as_deref(),
        dialog: false,
    };
    let view = action_view(state, &visit, resource.as_ref(), &shown, page)?;
    Ok(view.with_input(&request).into_response())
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
pub(super) fn shown_notice(state: &State, lang: &str, notice: &crate::Notice) -> Notice {
    crate::shell::translated(&state.0, lang, notice.stored())
}

/// What an action that ran on `ran` records says: its own words, `own`, and, where it left records
/// out, how many it ran on, how many are gone, such as deleted by someone else meanwhile, and how
/// many the user may not run it on, with the reasons given; all in one notice.
fn outcome(
    state: &State,
    lang: &str,
    own: Option<Notice>,
    ran: u64,
    (refused, gone): (&Refusals, u64),
) -> Option<Notice> {
    if refused.count == 0 && gone == 0 {
        return own;
    }
    let i18n = &state.0.i18n;
    let counted = |text: &str, count: u64, args: &[(&str, String)]| {
        i18n.choice(lang, text, i64::try_from(count).unwrap_or(i64::MAX), args)
    };
    let done = match ran {
        0 => i18n.get(lang, "Nothing was done", &[]),
        ran => counted(":count done.", ran, &[]),
    };
    let mut left_out = Vec::new();
    if gone > 0 {
        left_out.push(counted(
            ":count gone: someone may have deleted it.|:count gone: someone may have deleted them.",
            gone,
            &[],
        ));
    }
    // Last, as the application's reasons end as it wrote them. They may name their records: the
    // first few say enough.
    let reasons: Vec<String> = refused
        .reasons
        .iter()
        .take(3)
        .map(|reason| i18n.get(lang, reason, &[]))
        .collect();
    if refused.count > 0 {
        left_out.push(match reasons.is_empty() {
            true => counted(
                ":count left out: you may not do this with it.|:count left out: you may not do this with them.",
                refused.count,
                &[],
            ),
            false => counted(
                ":count left out: :reasons",
                refused.count,
                &[("reasons", reasons.join(" · "))],
            ),
        });
    }
    let left_out = left_out.join(" ");
    let Some(mut notice) = own else {
        let mut notice = Notice::new(Color::Warning, done);
        notice.body = Some(left_out);
        return Some(notice);
    };
    let words = [notice.body.take(), Some(done), Some(left_out)];
    notice.body = Some(words.into_iter().flatten().collect::<Vec<_>>().join(" "));
    // It asks for attention, and stays until it was read.
    if notice.color != Color::Danger {
        notice.color = Color::Warning;
    }
    notice.closes_after = None;
    Some(notice)
}

/// Goes on to `next`, usually the table the action was run from, showing `notices` there: with
/// the script the page comes back in place, the table refreshed and any dialog gone. An action
/// of a related list under a record's form, which names its list (`Navis-List`), brings back
/// that list alone, so the form above it keeps what is typed, and its notices come with the
/// answer.
pub(super) async fn back_with(
    settings: &crate::panel::Settings,
    request: &Request,
    notices: Vec<Notice>,
    next: String,
) -> laravel::Result<Response> {
    let notices = sent_notices(settings, request, notices);
    if request.header("hx-request") != Some("true") {
        request.session()?.flash(NOTICES_KEY, notices);
        return Ok(Redirect::to(next).into_response());
    }
    if let Some(list) = request.header("navis-list").filter(|list| is_related_list(list)) {
        let id = format!("#{list}");
        let location = serde_json::json!({ "path": next, "target": id, "select": id, "swap": "morph:outerHTML" });
        let response = ().into_response().with_header("hx-location", header_json(&location));
        return with_notices(settings, request, response, notices).await;
    }
    request.session()?.flash(NOTICES_KEY, notices);
    let location = serde_json::json!({ "path": next, "target": "body", "swap": "morph:innerHTML" });
    Ok(().into_response().with_header("hx-location", header_json(&location)))
}

/// `notices` and those sent with `Notice::send` during the request, which go along.
pub(super) fn sent_notices(
    settings: &crate::panel::Settings,
    request: &Request,
    mut notices: Vec<Notice>,
) -> Vec<Notice> {
    let lang = shell::language(settings, request);
    let sent = crate::action::take_sent().into_iter();
    notices.extend(sent.map(|notice| shell::translated(settings, &lang, notice)));
    notices
}

/// `response` with `notices` for the script to show at once, beside what it draws.
pub(super) async fn with_notices(
    settings: &crate::panel::Settings,
    request: &Request,
    response: Response,
    mut notices: Vec<Notice>,
) -> laravel::Result<Response> {
    if notices.is_empty() {
        return Ok(response);
    }
    // The notices' buttons are for the records as the action left them.
    crate::answers::forget(request);
    settle_notices(settings, request, &mut notices).await?;
    let views = shell::drawn_views(settings, &notices)?;
    let trigger = serde_json::json!({ "navis:notify": { "notifications": views } });
    Ok(response.with_header("hx-trigger", header_json(&trigger)))
}

/// Whether `id` is the id of a related list under a record's form: `nv-related-` and the
/// relation's name.
pub(super) fn is_related_list(id: &str) -> bool {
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
    /// The table, or the page, to come back to.
    back: &'a str,
    /// Run from a button of a notice or of a page of blocks, as its form says again.
    button: bool,
    /// Every record a list matches, when it is for those: its form names the list, not the records.
    all: Option<&'a AllMatching>,
    /// The related list it is run from, as its form says again: the handler gets its parent.
    via: Option<&'a str>,
    /// Shown over the page the script sent it from, not on a page of its own.
    dialog: bool,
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
    // What it runs on: the record, unless the question or the window's heading names it, or how
    // many are selected.
    let window = shown.info.window.clone().unwrap_or_default();
    let subject = match single {
        Some(_) if question.is_some() || window.heading_names("title") => None,
        None if window.heading_names("count") => None,
        Some(title) => Some(title),
        None => Some(i18n.choice(lang, "1 record selected|:count records selected", count, &[])),
    };
    let dialog = shown.dialog;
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
    let mut explain = shown
        .info
        .explain
        .as_deref()
        .map(|text| Value::from(i18n.choice(lang, text, count, &args)));
    let mut window = window.view(&crate::i18n::Names { i18n, lang }, count, &args);
    // What the action does stands under its question; without one, under the window's heading,
    // unless the window says something there itself.
    if question.is_none() && window["description"].is_null() {
        window["description"] = explain.take().unwrap_or_default();
    }
    window_shown(&mut data, window, dialog);
    data["question"] = serde_json::to_value(question)?;
    data["explain"] = explain.unwrap_or_default();
    data["subject"] = serde_json::to_value(subject)?;
    if let Some(all) = shown.all {
        data["all"] = serde_json::json!({ "count": all.count, "list": all.list });
        if all.grown {
            data["grown"] = Value::from(more_match(state, lang, all.count));
        }
    } else {
        data["records"] = serde_json::to_value(&page.keys)?;
    }
    let mut form_blocks = serde_json::to_value(crate::block::form_blocks(
        &page.sections,
        state.0.form_columns.count(),
        true,
    ))?;
    crate::block::translate_captions(&mut form_blocks, &crate::i18n::Names { i18n, lang });
    data["form_blocks"] = form_blocks;
    data["sections"] = serde_json::to_value(page.sections)?;
    data["asks"] = Value::from(shown.info.asks);
    data["color"] = Value::from(shown.info.color.as_str());
    if shown.info.color != Color::Neutral {
        data["heading_color"] = data["color"].clone();
    }
    data["back_url"] = Value::from(shown.back);
    data["button"] = Value::from(shown.button);
    data["via"] = Value::from(shown.via);
    data["in_dialog"] = Value::from(dialog);
    data["on_page"] = Value::from(!dialog);
    data["drawer"] = Value::from(shown.info.place == Place::Drawer);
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

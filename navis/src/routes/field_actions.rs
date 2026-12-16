//! A form's field actions and "Choose…" buttons, with the drafts and questions they keep in the
//! session.

use super::*;

/// The session key of a field action's question, asked on the form's page it sends the browser
/// back to when the script didn't ask it.
pub(super) const ASKING_KEY: &str = "navis.asking";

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
pub(super) async fn sent_values(request: &mut Request) -> laravel::Result<serde_json::Map<String, Value>> {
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
pub(super) fn sent_text(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

/// What the form sent to its pickers, or everything when one of its fields waits for another:
/// nothing is read when it has neither.
pub(super) async fn sent_picks(
    resource: &dyn AnyResource,
    request: &mut Request,
) -> laravel::Result<serde_json::Map<String, Value>> {
    if !resource.waits(request, true)?.is_empty() || !resource.waits(request, false)?.is_empty() {
        return sent_values(request).await;
    }
    let fields = with_rows(resource, resource.picker_fields(request)?);
    if fields.is_empty() {
        return Ok(serde_json::Map::new());
    }
    let mut sent = sent_values(request).await?;
    sent.retain(|name, _| fields.contains(&name.as_str()));
    Ok(sent)
}

/// The most records a field that picks several takes: every one is a parameter of one query, and
/// SQLite takes 32,766 of them.
const MOST_PICKS: usize = 10_000;

/// What the form sent that its fields don't offer, as messages at them: a pick outside the
/// related resource's scope or the field's options, or, where the user doesn't see the related
/// records, any other than the record's own; and, in a field that waits for another, what doesn't
/// fit the other's value as it was sent. `hidden` are the fields hidden as the form was sent.
pub(super) async fn refused_picks<U>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    request: &Request,
    sent: &serde_json::Map<String, Value>,
    (form, hidden): (FormSent<'_>, &[&'static str]),
) -> laravel::Result<Option<InvalidInput>> {
    let key = match form {
        FormSent::Record(key) => Some(key),
        FormSent::New { .. } | FormSent::Action => None,
    };
    let reader = reader(state, visit);
    let waits = resource.waits(request, key.is_some())?;
    let given = given_as_sent(resource, &waits, request, sent, (form, hidden), reader).await?;
    let mut refused = Vec::new();
    let mut too_many = Vec::new();
    for field in resource.picker_fields(request)? {
        let wait = waits.iter().find(|wait| wait.field == field);
        let other = wait.map(|wait| (wait.other, given.get(wait.other).map(String::as_str)));
        let for_other = other.and_then(|(_, given)| given);
        let Some(picker) = resource.picker(request, field, state.0.pickers, for_other)? else {
            continue;
        };
        // Hidden, or left out of what was sent: the record keeps its own.
        if picker.is_morph() {
            let kind = other.map(|(other, _)| sent_choice(sent.get(other))).unwrap_or_default();
            let value = sent_choice(sent.get(field));
            // What one of them is without the other names no record.
            let half = !kind.is_empty() && value.is_empty();
            let fits =
                value.is_empty() || may_pick((resource, key), field, &picker, other, &value, request, reader).await?;
            if half || !fits {
                refused.push(field);
            }
            continue;
        }
        let Some(related) = picker.resource(&state.0.resources) else {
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
            let mut seen = std::collections::HashSet::new();
            let values: Vec<String> = values
                .into_iter()
                .filter(|value| !value.is_empty() && seen.insert(value.clone()))
                .collect();
            if values.len() > MOST_PICKS {
                too_many.push(field);
                continue;
            }
            if sees && !values.is_empty() && !related.offers_all(request, &picker, &values).await? {
                refused.push(field);
            }
            continue;
        }
        // One record: a list or anything else that isn't a key is refused, not passed over.
        let value = match sent.get(field) {
            // Left out, the record keeps its own, which the other field's new value may not fit.
            None if wait.is_some_and(|wait| wait.sent && wait.kept) && !hidden.contains(&field) => {
                match own_value(resource, request, key, field).await? {
                    Some(value) => value,
                    None => continue,
                }
            }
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
        if !may_pick((resource, key), field, &picker, other, &value, request, reader).await? {
            refused.push(field);
        }
    }
    let mut values = Vec::new();
    for wait in &waits {
        let Some(offered) = wait.values(given.get(wait.other).map(String::as_str)) else {
            continue;
        };
        let value = match sent.get(wait.field) {
            None if wait.sent && wait.kept && !hidden.contains(&wait.field) => {
                own_value(resource, request, key, wait.field).await?.unwrap_or_default()
            }
            value => sent_choice(value),
        };
        if !value.is_empty() && !offered.contains(&value) {
            values.push(wait.field);
        }
    }
    if refused.is_empty() && too_many.is_empty() && values.is_empty() {
        return Ok(None);
    }
    let i18n = &state.0.i18n;
    let not_offered = i18n.get(&visit.lang, "Choose one of the offered records.", &[]);
    let most = crate::format::Formats::new(&visit.lang).number(MOST_PICKS as f64, 0);
    let fewer = i18n.get(&visit.lang, "Choose at most :count records.", &[("count", most)]);
    let errors = refused.into_iter().fold(InvalidInput::new(), |errors, field| {
        errors.with(field, not_offered.clone())
    });
    let errors = values.into_iter().fold(errors, |errors, field| {
        errors.with(field, i18n.get(&visit.lang, NOT_A_CHOICE, &[]))
    });
    Ok(Some(
        too_many
            .into_iter()
            .fold(errors, |errors, field| errors.with(field, fewer.clone())),
    ))
}

/// What is wrong with a value that a field waiting for another doesn't offer for what the other
/// holds.
const NOT_A_CHOICE: &str = "Choose one of the offered values.";

/// What was sent for a field of one choice, as text: a list, or anything else that isn't one
/// value, as no choice is written, so it is refused, not passed over.
fn sent_choice(sent: Option<&Value>) -> String {
    match sent {
        None | Some(Value::Null) => String::new(),
        Some(value) => sent_text(value).unwrap_or_else(|| value.to_string()),
    }
}

/// What the record with the key `key` holds in `field`, unless that is nothing.
async fn own_value(
    resource: &dyn AnyResource,
    request: &Request,
    key: Option<&str>,
    field: &str,
) -> laravel::Result<Option<String>> {
    let Some(key) = key else { return Ok(None) };
    let own = resource.stored(request, key, field).await?;
    Ok(own.filter(|value| !value.is_empty()))
}

/// What the fields of a resource's form that wait for another are given by what it sent, `sent`,
/// as the input struct reads it: a field shown but not sent gives what the form starts it with, a
/// hidden one nothing.
pub(super) async fn given_as_sent(
    resource: &dyn AnyResource,
    waits: &[form::Wait],
    request: &Request,
    sent: &serde_json::Map<String, Value>,
    (form, hidden): (FormSent<'_>, &[&'static str]),
    reader: Reader<'_>,
) -> laravel::Result<Given> {
    let mut held = std::collections::HashMap::new();
    for wait in waits {
        let other = wait.other;
        let record = matches!(form, FormSent::Record(_));
        let value = match (wait.from, sent.get(other)) {
            _ if hidden.contains(&other) => None,
            (form::From::Sent, Some(sent)) => sent_text(sent),
            // Not sent for a record, the field keeps what the record has.
            (form::From::Sent, None) if !record => None,
            (form::From::Absent, _) if !record => None,
            _ => started_with(resource, request, form, other, reader)
                .await?
                .and_then(|typed| wait.read(&typed, reader)),
        };
        if let Some(value) = value {
            held.insert(other, value);
        }
    }
    let key = match form {
        FormSent::Record(key) => Some(key),
        FormSent::New { .. } | FormSent::Action => None,
    };
    given(waits, &held, Some((resource, key)), request, reader).await
}

/// What an action's form sent that its fields waiting for another don't offer for what
/// the other holds.
pub(super) async fn refused_choices(
    waits: &[form::Wait],
    request: &mut Request,
    reader: Reader<'_>,
) -> laravel::Result<Option<InvalidInput>> {
    if waits.is_empty() {
        return Ok(None);
    }
    let sent = sent_values(request).await?;
    let text = |field: &str| sent.get(field).and_then(sent_text).unwrap_or_default();
    let held = waits.iter().map(|wait| (wait.other, text(wait.other))).collect();
    let given = given(waits, &held, None, request, reader).await?;
    let refused: Vec<&'static str> = waits
        .iter()
        .filter(|wait| {
            let value = sent_choice(sent.get(wait.field));
            let offered = wait.values(given.get(wait.other).map(String::as_str));
            !value.is_empty() && offered.is_some_and(|offered| !offered.contains(&value))
        })
        .map(|wait| wait.field)
        .collect();
    Ok((!refused.is_empty()).then(|| {
        refused.into_iter().fold(InvalidInput::new(), |errors, field| {
            errors.with(field, reader.i18n.get(reader.lang, NOT_A_CHOICE, &[]))
        })
    }))
}

/// A form opened again with `?_picked[field]=value`, from the page its user chose a record on:
/// what it held before, kept once in the session, with the pick, as what was sent. Answers with
/// that, empty for a form opened any other way.
pub(super) fn restore_draft(request: &Request, form: &str) -> laravel::Result<serde_json::Map<String, Value>> {
    let picked: Vec<(String, String)> = form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .filter_map(|(name, value)| {
            let field = name.strip_prefix("_picked[")?.strip_suffix(']')?;
            Some((field.to_owned(), value.into_owned()))
        })
        .collect();
    if picked.is_empty() {
        return Ok(serde_json::Map::new());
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
        if let Some(field) = form::RowField::of(&field) {
            pick_in_row(&mut input, field, value);
            continue;
        }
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
    session.now("_old_input", input.clone());
    Ok(input)
}

/// Puts `value` in the row of the draft `input` it was picked for; nowhere when the draft is gone.
fn pick_in_row(input: &mut serde_json::Map<String, Value>, field: form::RowField<'_>, value: String) {
    let rows = input.get_mut(field.list).and_then(Value::as_array_mut);
    let row = rows.zip(field.at).and_then(|(rows, at)| rows.get_mut(at));
    if let Some(row) = row.and_then(Value::as_object_mut) {
        row.insert(field.name.to_owned(), Value::String(value));
    }
}

/// The row of `list` whose "Choose…" button sent the form: its place among the rows, and the key
/// of its record.
fn chosen_row(
    resource: &dyn AnyResource,
    input: &serde_json::Map<String, Value>,
    list: &str,
) -> Option<(usize, Option<String>)> {
    let rows = input.get(list)?.as_array()?;
    let at = rows.iter().position(|row| row.get(form::CHOOSE).is_some())?;
    let key = resource
        .list_shapes()
        .into_iter()
        .find_map(|(name, shape)| match shape {
            form::ListShape::Records { key, .. } if name == list => Some(key),
            _ => None,
        })?;
    let own = rows[at].get(key).and_then(sent_text).filter(|key| !key.is_empty());
    Some((at, own))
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
    mut field: String,
    mut request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let in_rows = form::RowField::of(&field).map(|field| (field.list.to_owned(), field.name.to_owned()));
    if in_rows.is_none() && !resource.picker_fields(&request)?.contains(&field.as_str()) {
        return Err(laravel::abort(404));
    }
    let form = match key.as_deref() {
        Some(key) => state
            .0
            .url(&format!("/{slug}/{}/edit", crate::table::list::encode_segment(key))),
        None => state.0.url(&format!("/{slug}/create")),
    };
    as_lists(&mut request, resource.list_shapes());
    with_whole_morphs(&mut request, resource.as_ref(), key.as_deref()).await?;
    let mut input = sent_values(&mut request).await?;
    let given = given_to(
        resource.as_ref(),
        &field,
        &request,
        &input,
        key.as_deref(),
        reader(&state, &visit),
    )
    .await?;
    let mut row = None;
    let picker = match &in_rows {
        Some((list, name)) => {
            let (at, own) = chosen_row(resource.as_ref(), &input, list).ok_or_else(|| laravel::abort(404))?;
            field = format!("{list}.{at}.{name}");
            row = own;
            let of_row = form::RowField {
                list,
                at: Some(at),
                name,
            };
            let of = (key.as_deref(), row.as_deref());
            let reader = reader(&state, &visit);
            resource.row_picker(&request, of_row, of, reader).await?
        }
        None => match resource.picker(&request, &field, state.0.pickers, given.as_deref())? {
            Some(picker) => picker,
            None => return Err(laravel::abort(404)),
        },
    };
    // What the form holds in the fields this one waits for, which its page of records keeps.
    let waits_for: Vec<(&'static str, String)> = waits_before(&resource.waits(&request, key.is_some())?, &field)
        .iter()
        .filter(|wait| wait.from == form::From::Sent)
        .map(|wait| {
            (
                wait.other,
                input.get(wait.other).and_then(sent_text).unwrap_or_default(),
            )
        })
        .collect();
    input.remove("_token");
    // Never a password or another secret, nor a file, in the session.
    for unkept in resource.unkept_fields() {
        input.remove(unkept);
    }
    for withheld in resource.withheld_fields(&request)? {
        input.remove(withheld);
    }
    let copied = input.get("_replicate").and_then(sent_text);
    let sent_by = match key.as_deref() {
        Some(key) => FormSent::Record(key),
        None => FormSent::New {
            copy: copied.as_deref(),
        },
    };
    let withheld = resource.withheld_fields(&request)?;
    let rows = read_rows(
        &mut request,
        resource.as_ref(),
        sent_by,
        &withheld,
        reader(&state, &visit),
    )
    .await?;
    for (list, rows) in rows.draft() {
        match rows {
            Some(rows) => input.insert(list.to_owned(), rows),
            None => input.remove(list),
        };
    }
    if let Some(record) = key.as_deref().or(copied.as_deref()) {
        for (secret, _) in resource.encrypted_values(&request, record).await? {
            input.remove(secret);
        }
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
    let related = picker
        .resource(&state.0.resources)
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
    if let Some(row) = row.as_deref() {
        pairs.append_pair("row", row);
    }
    pairs.append_pair("back", &form);
    for (name, value) in &waits_for {
        pairs.append_pair(&format!("_for[{name}]"), value);
    }
    let pick = state.0.url(&format!("/pick/{slug}/{field}?{}", pairs.finish()));
    Ok(Redirect::to(pick).into_response())
}

/// What a form sends to one of its fields' actions besides its fields: the table to come back
/// to, and that the action's question was answered.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct FieldActionSent {
    #[serde(default)]
    pub(super) back: Option<String>,
    #[serde(default, rename = "_confirmed")]
    confirmed: Option<String>,
    /// The related list the form was opened from.
    #[serde(default, rename = "_via")]
    pub(super) via: Option<String>,
    /// The form whose picker the record is for, and the picker's field.
    #[serde(default, rename = "_pick_for")]
    pick_for: Option<String>,
    #[serde(default, rename = "_pick_field")]
    pick_field: Option<String>,
    /// The record the new record is a copy of.
    #[serde(default, rename = "_replicate")]
    pub(super) replicate: Option<String>,
    /// The columns the copy left out.
    #[serde(default, rename = "_except")]
    pub(super) except: Option<String>,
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
///
/// [`OPTIONS`] is no action of the application's: it only brings the form back.
pub(super) async fn field_action<U: PanelUser>(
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
    // Nothing for a field the user isn't allowed, nor from the action below.
    let withheld = resource.withheld_fields(&request)?;
    save::without_unsent(&mut request, withheld.clone());
    with_whole_morphs(&mut request, resource.as_ref(), key).await?;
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
    // A closure that takes the list's record gets it: of the list a new record joins, as its
    // form read it, or of the one the record is in.
    let handler = Handler::Field(field, action);
    let list = match (key, sent.via.as_deref()) {
        (None, Some(via)) => Some(via_of(state, &visit, &request, resource.as_ref(), via).await?.0),
        _ => None,
    };
    let parent = match (key, sent.via.as_deref()) {
        (None, _) => list
            .as_ref()
            .filter(|_| resource.takes(handler).parent)
            .map(|list| list.parent.clone()),
        (Some(key), via) => {
            let keys = [key.to_owned()];
            parent_of(state, &visit, &request, (resource.as_ref(), handler), (via, &keys)).await?
        }
    };
    if let Some(parent) = parent {
        parts.extensions.insert(parent);
    }
    let ran = if action == OPTIONS {
        may_redraw(resource.as_ref(), &request, key, field).await?;
        FieldRan::Done(crate::action::Done::default())
    } else {
        resource
            .field_action((&request, parts), key, field, action, sent_to)
            .await?
    };
    let back = back_on(state, resource.as_ref(), &request, sent.back.as_deref());
    let script = request.header("hx-request") == Some("true");
    if !script {
        save::without_stored_secrets(&mut request, resource.as_ref(), key.or(sent.replicate.as_deref())).await?;
        let form = match key {
            Some(key) => FormSent::Record(key),
            None => FormSent::New {
                copy: sent.replicate.as_deref(),
            },
        };
        let rows = read_rows(&mut request, resource.as_ref(), form, &withheld, reader(state, &visit)).await?;
        put_rows(&mut request, rows.kept);
    }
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
                "explain": explain.map(|text| i18n.get(&visit.lang, &text, &args)),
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
            let mut set = as_the_form_shows_it(done.set, &resource.money_fields(), &visit.lang);
            set.retain(|(name, _)| !withheld.contains(name));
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
        // Still opened from the list or the picker it was, the copy of the same record, and
        // coming back where it would.
        let mut query = form_urlencoded::Serializer::new(String::new());
        for (name, value) in [
            ("via", &sent.via),
            ("replicate", &sent.replicate),
            ("except", &sent.except),
            ("pick_for", &sent.pick_for),
            ("pick_field", &sent.pick_field),
            ("back", &sent.back),
        ] {
            if let Some(value) = value {
                query.append_pair(name, value);
            }
        }
        let query = query.finish();
        let page = if query.is_empty() {
            page
        } else {
            format!("{page}?{query}")
        };
        return Ok(Redirect::to(page).with_input(&request).into_response());
    }
    // The form again, with what it holds now, its pickers' records included.
    let picks = sent_picks(resource.as_ref(), &mut request).await?;
    let reader = Reader {
        sent: Some(&picks),
        ..reader(state, &visit)
    };
    let (mut sections, editing, record) = match key {
        Some(key) => match resource.edit_form(&request, key, reader).await? {
            Some(form) => (
                form.sections,
                Some((key, form.title, form.deletable)),
                Some(form.record),
            ),
            None => return Err(laravel::abort(404)),
        },
        None => {
            let mut sections = resource.new_form(&request, reader).await?;
            // Still tied to the list's record.
            if let Some(list) = &list {
                list.lock(&mut sections);
            }
            (sections, None, None)
        }
    };
    form::without_autofocus(&mut sections);
    let editing = editing
        .as_ref()
        .map(|(key, title, deletable)| Editing { key, title, deletable });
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
        limit_form(state, &request, resource.as_ref(), &mut data).await?;
    }
    if let Some(list) = &list {
        in_list(&mut data, &list.via);
    }
    let picking = pick_target(
        state,
        &visit,
        &request,
        resource.as_ref(),
        (sent.pick_for.as_deref(), sent.pick_field.as_deref()),
        key.is_some(),
    )?;
    if let Some(picking) = &picking {
        data["picking"] = picking.view();
    }
    if key.is_none() {
        data["replicate"] = Value::from(sent.replicate);
        data["except"] = Value::from(sent.except);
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
        crate::answers::forget(&request);
        settle_notices(&state.0, &request, &mut notices).await?;
        let views = shell::drawn_views(&state.0, &notices)?;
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
                (Some(money), Value::Number(amount)) if money.minor && amount.as_i64().is_some() => {
                    Value::String(form::minor_as_shown(
                        i128::from(amount.as_i64().unwrap_or_default()),
                        money.currency,
                        &formats,
                    ))
                }
                (Some(money), Value::Number(amount)) if !money.minor => {
                    Value::String(form::whole_as_shown(&amount.to_string(), money.currency, &formats))
                }
                (Some(money), Value::String(amount)) if !money.minor => {
                    Value::String(form::whole_as_shown(amount, money.currency, &formats))
                }
                _ => crate::action::as_typed(&value),
            };
            (name, shown)
        })
        .collect()
}

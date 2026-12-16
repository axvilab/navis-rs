//! Fields that wait for another: their options drawn again when the other changes, and the
//! records of a picker that waits.

use super::*;
use crate::form::Wait;

/// The last part of the address a form is sent to for what a field that waits for another offers
/// now. An action's address never starts with `_`.
pub(super) const OPTIONS: &str = "_options";

/// `POST {panel}/{resource}/fields/{field}/_options`: the form for a new record, sent as it stands
/// after the field `field` waits for changed. The script gets that field, and those that follow
/// it, drawn again; a page without it the form with what was typed. Nothing is saved.
pub(crate) async fn options<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, field)): Params<(String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    options_of(&auth, &state, &slug, None, &field, split(raw).await?).await
}

/// `POST {panel}/{resource}/{key}/fields/{field}/_options`: as [`options`], for a record's form.
pub(crate) async fn options_for_record<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, field)): Params<(String, String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    options_of(&auth, &state, &slug, Some(&key), &field, split(raw).await?).await
}

async fn options_of<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    slug: &str,
    key: Option<&str>,
    field: &str,
    (parts, mut request): (Parts, Request),
) -> laravel::Result<Response> {
    if request.header("hx-request") != Some("true") {
        return field_action(auth, state, slug, key, (field, OPTIONS), (parts, request)).await;
    }
    let visit = match enter_quietly(auth, state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(state, &visit, slug)?;
    may_redraw(resource.as_ref(), &request, key, field).await?;
    as_lists(&mut request, resource.list_shapes());
    // Nothing for a field the user isn't allowed.
    let withheld = resource.withheld_fields(&request)?;
    without_unsent(&mut request, withheld);
    let waits = resource.waits(&request, key.is_some())?;
    with_empty(&mut request, &waits);
    with_whole_morphs(&mut request, resource.as_ref(), key).await?;
    let sent: FieldActionSent = request.validate().await?;
    let values = sent_values(&mut request).await?;
    let reader = Reader {
        sent: Some(&values),
        ..reader(state, &visit)
    };
    let mut address = state.0.url(&format!("/{slug}"));
    let sections = match key {
        Some(key) => {
            address = format!("{address}/{}", crate::table::list::encode_segment(key));
            // An `edit` that takes the list's record gets it.
            let handler = (resource.as_ref(), Handler::Named("edit"));
            let keys = [key.to_owned()];
            if let Some(parent) = parent_of(state, &visit, &request, handler, (sent.via.as_deref(), &keys)).await? {
                request.extensions_mut().insert(parent);
            }
            match resource.edit_form(&request, key, reader).await? {
                Some(form) => form.sections,
                None => return Err(laravel::abort(404)),
            }
        }
        None => {
            let opened = Opened {
                via: sent.via.as_deref(),
                replicate: sent.replicate.as_deref(),
                except: sent.except.as_deref(),
            };
            new_sections(state, &visit, resource.as_ref(), &mut request, opened, reader)
                .await?
                .0
        }
    };
    drawn_options(state, &visit, sections, (&waits, field), address, request)
}

/// The fields of `waits`, and those they wait for, that the script didn't send, as sent empty: a
/// browser leaves out a select with nothing chosen when it is required, and the form is drawn
/// again as it stands, not as its record is.
pub(super) fn with_empty(request: &mut Request, waits: &[Wait]) {
    let names: Vec<&'static str> = waits.iter().flat_map(|wait| [wait.other, wait.field]).collect();
    request.transform_input(move |input| {
        for name in &names {
            input.entry((*name).to_owned()).or_insert_with(|| Value::from(""));
        }
    });
}

/// Lets a form be drawn again with the options of its field `field`: a 404 when the field waits for
/// no other, a 403 when the user may not save the form.
pub(super) async fn may_redraw(
    resource: &dyn AnyResource,
    request: &Request,
    key: Option<&str>,
    field: &str,
) -> laravel::Result<()> {
    if !resource
        .waits(request, key.is_some())?
        .iter()
        .any(|wait| wait.field == field)
    {
        return Err(laravel::abort(404));
    }
    if let Some(key) = key {
        return match resource.may_update(request, key).await? {
            true => Ok(()),
            false => Err(laravel::abort(403)),
        };
    }
    let may_create = resource.may_create(request).await?;
    if may_create.allowed() {
        Ok(())
    } else {
        Err(refusal::error(&may_create))
    }
}

/// The fields of `sections` that change with the one `field` waits for: those that wait for it,
/// and those that wait for them. `action` is the form's address.
pub(super) fn drawn_options<U>(
    state: &State,
    visit: &Visit<U>,
    sections: Vec<SectionView>,
    (waits, field): (&[Wait], &str),
    action: String,
    request: Request,
) -> laravel::Result<Response> {
    let mut changed: Vec<&str> = waits
        .iter()
        .filter(|wait| wait.field == field)
        .map(|wait| wait.other)
        .collect();
    // In the form's order, so one that waits for a field here comes after it.
    for wait in waits {
        if changed.contains(&wait.other) {
            changed.push(wait.field);
        }
    }
    let fields: Vec<_> = sections
        .into_iter()
        .flat_map(|section| section.fields)
        .filter(|drawn| changed[1..].contains(&drawn.name))
        .collect();
    let data = serde_json::json!({
        "lang": visit.lang,
        "chip_values": state.0.chip_values,
        "fields": fields,
        "action": action,
    });
    Ok(view("navis::resources.field-options", data)
        .with_input(&request)
        .into_response())
}

/// The waits that decide what the field `field` offers, its own first: the field it waits for may
/// wait for another, and so on.
pub(super) fn waits_before(waits: &[Wait], field: &str) -> Vec<Wait> {
    let mut before: Vec<Wait> = Vec::new();
    let mut next = field;
    while let Some(wait) = waits.iter().find(|wait| wait.field == next) {
        next = wait.other;
        before.push(wait.clone());
    }
    before
}

/// What the field `field` of a resource's form is given by the one it waits for, from what the
/// form holds, `typed`, as its boxes send it.
pub(super) async fn given_to(
    resource: &dyn AnyResource,
    field: &str,
    request: &Request,
    typed: &serde_json::Map<String, Value>,
    key: Option<&str>,
    reader: Reader<'_>,
) -> laravel::Result<Option<String>> {
    let mut waits = waits_before(&resource.waits(request, key.is_some())?, field);
    let Some(other) = waits.first().map(|wait| wait.other) else {
        return Ok(None);
    };
    waits.reverse();
    let mut sent = serde_json::Map::new();
    for wait in &waits {
        if let Some(typed) = typed.get(wait.other) {
            let read = sent_text(typed).and_then(|typed| wait.read(&typed, reader));
            sent.insert(wait.other.to_owned(), read.map_or(Value::Null, Value::String));
        }
    }
    let form = match key {
        Some(key) => FormSent::Record(key),
        None => FormSent::New { copy: None },
    };
    let mut given = given_as_sent(resource, &waits, request, &sent, (form, &[]), reader).await?;
    Ok(given.remove(other))
}

/// What a picker's address says the form holds in the fields its own waits for:
/// `_for[customer_id]=5`.
pub(super) fn waits_for(request: &Request) -> Vec<(String, String)> {
    form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .filter_map(|(name, value)| {
            let field = name.strip_prefix("_for[")?.strip_suffix(']')?;
            Some((field.to_owned(), value.into_owned()))
        })
        .collect()
}

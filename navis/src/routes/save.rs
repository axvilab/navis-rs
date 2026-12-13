//! Saving a form: what it sends read as the input struct reads it, and the answer after a save.

use super::*;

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
    /// The record the new record is a copy of, by [`Action::replicate`](crate::Action::replicate).
    #[serde(default, rename = "_replicate")]
    replicate: Option<String>,
    /// A step's "Next": the step, counted from 0, whose fields and those before it are only
    /// checked; nothing is saved.
    #[serde(default, rename = "_check")]
    check: Option<String>,
}

impl Sent {
    /// The step a "Next" checks, when the form was sent by one.
    fn step(&self) -> Option<usize> {
        self.check.as_deref()?.parse().ok()
    }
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
        return page_submit(&state, visit, page, None, (parts, &mut request)).await;
    }
    let resource = resource_of(&state, &visit, &slug)?;
    let typed = as_the_input_struct_reads_it(&mut request, &resource_shapes(resource.as_ref()), (&state, &visit.lang));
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
    // Read for `via` already, the list's record is there for a `store` that takes its parent.
    if let Some((via, _)) = &via {
        request.extensions_mut().insert(via.parent.clone());
    }
    // The record copied is read again, as the copy's form read it, for a `store` that takes it.
    if let Some(key) = sent.replicate.as_deref()
        && resource.takes(Handler::Named("store")).original
    {
        let copy = resource.original_of(&request, key).await?;
        request.extensions_mut().insert(copy);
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
    let sending = Sending {
        picks: &picks,
        picking: picking.as_ref(),
        via: shown.as_ref(),
    };
    if let Some(step) = sent.step() {
        // Nothing wrong so far: the next step opens; else the form comes back with what is.
        let Some(errors) = resource.check_step(&request, typed.refused(), step).await? else {
            return Ok(StatusCode::NO_CONTENT.into_response());
        };
        typed.put_back(&mut request);
        return answer(
            &state,
            &visit,
            resource.as_ref(),
            &request,
            sending,
            Saved::Invalid(errors),
            None,
        )
        .await;
    }
    let refused = match typed.refused() {
        Some(errors) => Some(errors),
        None => refused_picks(&state, &visit, resource.as_ref(), &request, &picks, None).await?,
    };
    let saved = match refused {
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
        return page_submit(&state, visit, page, None, (parts, &mut request)).await;
    }
    without_empty_passwords(&mut request, resource.password_fields());
    let typed = as_the_input_struct_reads_it(&mut request, &resource_shapes(resource.as_ref()), (&state, &visit.lang));
    without_unsent(&mut request, resource.unsent_fields(true));
    let sent: Sent = request.validate().await?;
    // Sent from a page opened from a related list that takes editing away, nothing is saved.
    if relation_limits(&state, resource.as_ref(), sent.via.as_deref()).is_some_and(|limits| !limits.edit) {
        return Err(laravel::abort(403));
    }
    // An `update` that takes the list's record gets it, with the record in that list.
    let handler = (resource.as_ref(), Handler::Named("update"));
    let keys = [key.clone()];
    if let Some(parent) = parent_of(&state, &visit, &request, handler, (sent.via.as_deref(), &keys)).await? {
        request.extensions_mut().insert(parent);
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
    let refused = match typed.refused() {
        Some(errors) => Some(errors),
        None => refused_picks(&state, &visit, resource.as_ref(), &request, &picks, Some(&key)).await?,
    };
    let saved = match refused {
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

/// What the form sent, written as its input struct reads it: each field as its kind reads it
/// (moments on the panel's clock in UTC, amounts of money in the units the field holds), lists
/// tidied. Returns what was typed in the fields their kinds rewrote or couldn't read, so a form
/// sent back with what is wrong shows it as typed. `reader` is the panel and the reader's
/// language.
pub(super) fn as_the_input_struct_reads_it(request: &mut Request, shapes: &Shapes, reader: (&State, &str)) -> Typed {
    let typed = by_kinds(request, shapes.kinds.clone(), reader);
    as_lists(request, shapes.lists.clone());
    without_new_files(request, shapes.file_lists.clone());
    typed
}

/// What the fields of a resource's form need before its input struct reads them.
fn resource_shapes(resource: &dyn AnyResource) -> Shapes {
    Shapes {
        kinds: resource.field_kinds(),
        lists: resource.list_shapes(),
        file_lists: resource.file_lists(),
    }
}

/// Each field sent as text, as its kind reads it. What a kind rewrote, left out or couldn't
/// read is kept as typed.
fn by_kinds(request: &mut Request, kinds: Vec<(&'static str, Fills)>, (state, lang): (&State, &str)) -> Typed {
    let typed = Typed::default();
    if kinds.is_empty() {
        return typed;
    }
    let (kept, refused) = (Arc::clone(&typed.kept), Arc::clone(&typed.refused));
    let (i18n, zone, lang) = (Arc::clone(&state.0.i18n), state.0.timezone.clone(), lang.to_owned());
    request.transform_input(move |input| {
        let formats = crate::format::Formats::new(&lang);
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        let mut refused = refused.lock().unwrap_or_else(PoisonError::into_inner);
        for (field, kind) in &kinds {
            let Some(Value::String(text)) = input.get(*field) else {
                continue;
            };
            let text = text.clone();
            let cx = FieldContext {
                name: field,
                lang: &lang,
                i18n: &i18n,
                formats: &formats,
                zone: &zone,
                now: laravel::time::Timestamp::now(),
            };
            match kind.read(&text, &cx).0 {
                Reading::Value(value) if value == text => continue,
                Reading::Value(value) => {
                    input.insert((*field).to_owned(), Value::String(value));
                }
                Reading::LeftOut => {
                    input.remove(*field);
                }
                Reading::Invalid(message) => {
                    if !refused.iter().any(|(name, _)| name == field) {
                        refused.push((*field, message));
                    }
                }
            }
            kept.push((*field, Value::String(text)));
        }
    });
    typed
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
pub(super) fn as_lists(request: &mut Request, shapes: Vec<(&'static str, form::ListShape)>) {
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

/// What the user typed in the fields their kinds rewrote before the input struct read them, and
/// what a kind couldn't read.
#[derive(Default)]
pub(super) struct Typed {
    kept: Arc<Mutex<Vec<(&'static str, Value)>>>,
    refused: Arc<Mutex<Vec<(&'static str, String)>>>,
}

impl Typed {
    /// What the fields' kinds couldn't read, each said under its field.
    pub(super) fn refused(&self) -> Option<InvalidInput> {
        let refused = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
        if refused.is_empty() {
            return None;
        }
        Some(refused.iter().fold(InvalidInput::new(), |errors, (field, message)| {
            errors.with(*field, message.clone())
        }))
    }

    pub(super) fn put_back(self, request: &mut Request) {
        let typed = std::mem::take(&mut *self.kept.lock().unwrap_or_else(PoisonError::into_inner));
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
                limit_form(state, request, resource, &mut data).await?;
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
            if key.is_none() {
                data["replicate"] = Value::from(sent.replicate.clone());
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

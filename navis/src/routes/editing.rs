//! The forms for a new record and for a record, and the markdown preview of a field.

use super::*;

/// The record a form edits.
#[derive(Clone, Copy)]
pub(super) struct Editing<'a> {
    pub(super) key: &'a str,
    /// What the record is called, such as "Casey Customer".
    pub(super) title: &'a str,
    /// The marks of the values the form is drawn with.
    pub(super) marks: &'a str,
    /// Whether the user may delete it, so the form offers that too.
    pub(super) deletable: &'a Answer,
}

/// A resource's form for a new record, or for the one being edited: a page of its own, or a
/// dialog when the request came from one.
pub(super) fn form_view<U: PanelUser>(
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

/// A form to draw again as it was sent.
pub(super) struct FormAgain<'a> {
    /// The record it changes, none for a new one.
    pub(super) key: Option<&'a str>,
    /// The records its pickers picked, which it shows as sent.
    pub(super) picks: &'a serde_json::Map<String, Value>,
    /// The form whose picker the record is for.
    pub(super) picking: Option<&'a PickTarget>,
    /// The related list of another record a new record is created from.
    pub(super) via: Option<&'a ViaShown>,
    /// The record a new one is a copy of, and the columns the copy leaves out.
    pub(super) copied: (Option<String>, Option<String>),
    pub(super) back: &'a str,
    /// Whether the field that takes the focus of an opened form takes it now.
    pub(super) autofocus: bool,
}

/// The template and data of a form sent by the script, drawn again.
pub(super) async fn form_again<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    request: &Request,
    again: FormAgain<'_>,
) -> laravel::Result<(&'static str, Value)> {
    let FormAgain {
        key,
        picking,
        via,
        back,
        ..
    } = again;
    let reader = Reader {
        sent: Some(again.picks),
        ..reader(state, visit)
    };
    let dialog = from_dialog(request);
    let mut form = match key {
        Some(key) => match resource.edit_form(request, key, reader).await? {
            Some(form) => Some(form),
            None => return Err(laravel::abort(404)),
        },
        None => None,
    };
    let mut sections = match &mut form {
        Some(form) => std::mem::take(&mut form.sections),
        None => resource.new_form(request, reader).await?,
    };
    // Still tied to the list's record.
    if let Some(via) = via {
        via.lock(&mut sections);
    }
    if !again.autofocus {
        form::without_autofocus(&mut sections);
    }
    let editing = key.zip(form.as_ref()).map(|(key, form)| Editing {
        key,
        title: &form.title,
        marks: &form.marks,
        deletable: &form.deletable,
    });
    let (template, mut data) = form_data(state, visit, resource, sections, editing, back, dialog)?;
    if key.is_some() {
        limit_form(state, request, resource, &mut data).await?;
    } else {
        data["replicate"] = Value::from(again.copied.0);
        data["except"] = Value::from(again.copied.1);
    }
    if let Some(via) = via {
        in_list(&mut data, &via.via);
    }
    if let Some(picking) = picking {
        data["picking"] = picking.view();
    }
    if !dialog {
        let which = match key {
            Some(_) => crate::screen::Which::Edit,
            None => crate::screen::Which::Create,
        };
        let record = form.as_ref().map(|form| &form.record);
        place_blocks(state, visit, resource, (which, record), request, &mut data).await?;
    }
    Ok((template, data))
}

/// The template and data of [`form_view`].
pub(super) fn form_data<U: PanelUser>(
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
    let called = editing.map(|editing| editing.title.to_owned());
    let window = window_view(state, &visit.lang, resource, WindowOf::Form, called);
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
    window_shown(&mut data, window, dialog);
    // A form with a file field sends the file too.
    let multipart = sections
        .iter()
        .flat_map(|section| &section.fields)
        .any(|field| matches!(field.control, "file" | "files"));
    data["multipart"] = Value::from(multipart);
    let mut form_blocks = serde_json::to_value(crate::block::form_blocks(
        &sections,
        state.0.form_columns.count(),
        editing.is_none(),
    ))?;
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
    data["marks"] = Value::from(editing.map(|editing| editing.marks));
    data["in_dialog"] = Value::from(dialog);
    data["drawer"] = Value::from(place == Place::Drawer);
    data["page"] = Value::from(page);
    let (click_away, unsaved) = resource.form_guards();
    data["click_away"] = Value::from(click_away.unwrap_or(state.0.close_on_click_away));
    data["warn_unsaved"] = Value::from(unsaved.unwrap_or(state.0.warn_unsaved));
    data["precognitive"] = Value::from(resource.form_precognitive().unwrap_or(state.0.precognitive));
    data["create_another"] = Value::from(state.0.create_another && resource.creates_another());
    data["picking"] = Value::Null;
    data["via"] = Value::Null;
    if let Some(editing) = editing.filter(|editing| !refusal::is_plain(editing.deletable)) {
        data["delete"] = serde_json::json!({
            "url": format!("{table}/actions/delete"),
            "key": editing.key,
            "question": state.0.i18n.get(&visit.lang, "Delete :title?", &[("title", editing.title.to_owned())]),
            "refused": why(state, &visit.lang, editing.deletable),
        });
    }
    let template = if dialog {
        "navis::resources.form-dialog"
    } else {
        "navis::resources.form"
    };
    Ok((template, data))
}

/// What the form for a new record was opened from.
pub(super) struct Opened<'a> {
    /// The related list the new record joins.
    pub(super) via: Option<&'a str>,
    /// The record it copies, and the columns the copy leaves out.
    pub(super) replicate: Option<&'a str>,
    pub(super) except: Option<&'a str>,
}

/// The sections of the form for a new record, as `opened` says, with the related list the record
/// joins, whose field is tied to the list's record.
pub(super) async fn new_sections<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    request: &mut Request,
    opened: Opened<'_>,
    reader: Reader<'_>,
) -> laravel::Result<(Vec<SectionView>, Option<ViaShown>)> {
    let via = match opened.via {
        Some(via) => Some(via_of(state, visit, request, resource, via).await?.0),
        None => None,
    };
    // Read for `via` already, the list's record is there for a `create` that takes its parent,
    // and the record copied for one that takes the copy.
    if let Some(via) = &via {
        request.extensions_mut().insert(via.parent.clone());
    }
    let reader = Reader {
        tied: via.as_ref().and_then(|via| via.fill.as_ref()),
        ..reader
    };
    let mut sections = match opened.replicate {
        Some(key) => {
            let copy = resource.original_of(request, key).await?;
            request.extensions_mut().insert(copy.clone());
            let except: Vec<&str> = opened.except.unwrap_or("").split(',').collect();
            resource.replica_form(request, &copy, &except, reader).await?
        }
        None => resource.new_form(request, reader).await?,
    };
    if let Some(via) = &via {
        via.lock(&mut sections);
    }
    Ok((sections, via))
}

/// `GET {panel}/{resource}/create`: the form for a new record.
pub(crate) async fn create<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address(slug): Address<String>,
    Query(query): Query<BackQuery>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    // Kept for the resource's `create`, which takes its arguments as a handler does.
    let (_, mut request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    if !resource.has_form() {
        return Err(laravel::abort(404));
    }
    let may_create = resource.may_create(&request).await?;
    if !may_create.allowed() {
        return Err(refusal::error(&may_create));
    }
    let back = back_on(&state, resource.as_ref(), &request, query.back.as_deref());
    let draft = restore_draft(&request, &form_url(&state, &slug, None))?;
    // Back from choosing a record, the copy's form is still the copy's.
    let of_draft = |name: &str| draft.get(name).and_then(Value::as_str).map(str::to_owned);
    let replicate = query.replicate.clone().or_else(|| of_draft("_replicate"));
    let except = query.except.clone().or_else(|| of_draft("_except"));
    let picking = pick_target(
        &state,
        &visit,
        &request,
        resource.as_ref(),
        (query.pick_for.as_deref(), query.pick_field.as_deref()),
        false,
    )?;
    let opened = Opened {
        via: query.via.as_deref(),
        replicate: replicate.as_deref(),
        except: except.as_deref(),
    };
    let reader = reader(&state, &visit);
    let (sections, via) = new_sections(&state, &visit, resource.as_ref(), &mut request, opened, reader).await?;
    let back = match &via {
        // Back to the record whose list the new one joins, unless the list's own page asks.
        Some(via) if query.back.is_none() => via.back.clone(),
        _ => back,
    };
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
    // The copy's form names the record copied to its save.
    data["replicate"] = Value::from(replicate);
    data["except"] = Value::from(except);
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
    Address((slug, key)): Address<(String, String)>,
    Query(query): Query<BackQuery>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    // Kept for the resource's `edit`, which takes its arguments as a handler does.
    let (_, mut request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    restore_draft(&request, &edit_url(&state, &slug, &key))?;
    // Opened from a related list that takes editing away there is no form; one that takes
    // deleting away offers no delete.
    let limits = relation_limits(&state, resource.as_ref(), query.via.as_deref());
    if limits.as_ref().is_some_and(|limits| !limits.edit) {
        return Err(laravel::abort(403));
    }
    // An `edit` that takes the list's record gets it, with the record in that list.
    let handler = (resource.as_ref(), Handler::Named("edit"));
    let keys = [key.clone()];
    if let Some(parent) = parent_of(&state, &visit, &request, handler, (query.via.as_deref(), &keys)).await? {
        request.extensions_mut().insert(parent);
    }
    let Some(form) = resource.edit_form(&request, &key, reader(&state, &visit)).await? else {
        return Err(laravel::abort(404));
    };
    let deletes = limits.as_ref().is_none_or(|limits| limits.delete);
    let back = back_on(&state, resource.as_ref(), &request, query.back.as_deref());
    let editing = Editing {
        key: &key,
        title: &form.title,
        marks: &form.marks,
        deletable: if deletes { &form.deletable } else { &refusal::no() },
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
        in_list(&mut data, &limits.via);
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
        &request,
        resource.as_ref(),
        (query.pick_for.as_deref(), query.pick_field.as_deref()),
        true,
    )?;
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

/// The longest text a markdown preview draws, as `MarkdownText` says it.
const MARKDOWN_MAX_CHARS: usize = 200_000;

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

/// `POST {panel}/markdown/page`: a markdown field's text as the panel shows it, on a page of its
/// own, for the field's Preview button without the script. The button sends the whole form, its
/// own name `_preview` holding the field's name, so the text is read by that name.
pub(crate) async fn markdown_page<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let sent: serde_json::Map<String, Value> = request.parse()?;
    let field = sent.get("_preview").and_then(Value::as_str).unwrap_or_default();
    let text = sent.get(field).and_then(Value::as_str).unwrap_or_default();
    if text.chars().count() > MARKDOWN_MAX_CHARS {
        return Err(laravel::abort(413));
    }
    let page = Page {
        title: state.0.i18n.get(&visit.lang, "Preview", &[]),
        current: "",
    };
    let mut data = shell::context(&state.0, &visit.visitor(), &page);
    data["html"] = Value::from(crate::markdown::to_html(text));
    data["empty"] = Value::from(state.0.i18n.get(&visit.lang, "Nothing to preview yet.", &[]));
    Ok(view("navis::markdown-page", data).into_response())
}

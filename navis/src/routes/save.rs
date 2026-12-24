//! Saving a form: what it sends read as the input struct reads it, and the answer after a save.

use laravel::http::Next;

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
    /// The columns the copy left out, by name, joined by commas.
    #[serde(default, rename = "_except")]
    except: Option<String>,
}

/// The marks of what the record held as the form was drawn.
#[laravel::input]
#[validate(anyone)]
struct Marked {
    #[serde(default, rename = "_marks")]
    marks: Option<String>,
}

/// `POST {panel}/{resource}`: creates a record from the form.
pub(crate) async fn store<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address(slug): Address<String>,
    FormRequest(raw): FormRequest,
) -> laravel::Result<Response> {
    send_new(&auth, &state, slug, raw, None).await
}

/// [`store`], or with `next` a Precognition request, whose fields are checked there.
pub(super) async fn send_new<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    slug: String,
    raw: laravel::axum::extract::Request,
    next: Option<Next>,
) -> laravel::Result<Response> {
    let (parts, mut request) = split(raw).await?;
    let visit = match enter(auth, state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    if let Some(page) = state.0.pages.get(&slug) {
        own_address(&slug, page, None)?;
        if !visit.pages.iter().any(|seen| seen == &slug) {
            return Err(laravel::abort(403));
        }
        return page_submit(state, visit, page, (None, None), (parts, &mut request), next).await;
    }
    let resource = resource_of(state, &visit, &slug)?;
    let (conditions, typed) = ready_new(state, &visit, resource.as_ref(), &mut request).await?;
    let sent: Sent = request.validate().await?;
    let via = match sent.via.as_deref() {
        Some(via) => Some(via_of(state, &visit, &request, resource.as_ref(), via).await?),
        None => None,
    };
    if let Some(fill) = via.as_ref().and_then(|(via, _)| via.fill.clone()) {
        // Tied to the list's record, whatever the form sent.
        request.transform_input(move |input| {
            for (field, value) in fill.values() {
                input.insert(field.to_owned(), Value::from(value));
            }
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
    if let Some(key) = sent.replicate.as_deref() {
        let mut times = resource.exact_times(&request, key, None, reader(state, &visit)).await?;
        // A column left out of the copy was typed, whatever the record copied has there.
        let except = sent.except.as_deref().unwrap_or_default();
        times.retain(|time| !except.split(',').any(|name| name == time.field));
        with_exact_times(&mut request, &typed, times);
    }
    let form = FormSent::New {
        copy: sent.replicate.as_deref(),
    };
    let hidden = conditions
        .hide(&mut request, &typed, resource.as_ref(), form, reader(state, &visit))
        .await?;
    let mut picks = sent_picks(resource.as_ref(), &mut request).await?;
    let mut left_out = resource.unsent_fields(&request, false)?;
    left_out.extend(&hidden);
    let mut rows = read_rows(&mut request, resource.as_ref(), form, &left_out, reader(state, &visit)).await?;
    let picking = pick_target(
        state,
        &visit,
        &request,
        resource.as_ref(),
        (sent.pick_for.as_deref(), sent.pick_field.as_deref()),
        false,
    )?;
    let (shown, within) = match via {
        Some((shown, query)) => (Some(shown), Some(query)),
        None => (None, None),
    };
    let via = within.zip(shown.as_ref()).map(|(query, shown)| crate::resource::Via {
        query,
        foreign_key: shown.fill.as_ref().map_or("", |fill| fill.foreign_key),
        attach: shown.attach.clone(),
    });
    if let Some(next) = next {
        let check = resource
            .form_check(&request, None, reader(state, &visit).names())
            .await?;
        let refused = rows.and_refused(typed.refused());
        return check_ahead(next, &mut request, check, refused, (state, &visit.lang)).await;
    }
    let refused = match rows.and_refused(typed.refused()) {
        Some(errors) => Some(errors),
        None => {
            refused_picks(
                state,
                &visit,
                resource.as_ref(),
                &request,
                &picks,
                (form, &hidden),
                |_| true,
            )
            .await?
        }
    };
    let saved = match refused {
        Some(errors) => Saved::Invalid(errors),
        None => {
            resource
                .store(
                    &request,
                    (hidden, std::mem::take(&mut rows.sent)),
                    picking.as_ref().map(|picking| &picking.picker),
                    visit.seen(state),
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
        typed.over(&mut picks);
        typed.put_back(&mut request);
        let script = from_script(&request);
        rows.put_back(&mut request, &mut picks, script);
        if !script {
            without_stored_secrets(&mut request, resource.as_ref(), sent.replicate.as_deref()).await?;
        }
    }
    let sending = Sending {
        picks: &picks,
        picking: picking.as_ref(),
        via: shown.as_ref(),
    };
    answer(state, &visit, resource.as_ref(), &request, sending, saved, None).await
}

/// `POST {panel}/{resource}/{key}`: saves a record from the form.
pub(crate) async fn update<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address(address): Address<(String, String)>,
    FormRequest(raw): FormRequest,
) -> laravel::Result<Response> {
    send_record(&auth, &state, address, raw, None).await
}

/// [`update`], or with `next` a Precognition request, whose fields are checked there.
pub(super) async fn send_record<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    (slug, key): (String, String),
    raw: laravel::axum::extract::Request,
    next: Option<Next>,
) -> laravel::Result<Response> {
    let (parts, mut request) = split(raw).await?;
    let visit = match enter(auth, state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    // What a form of a page with a key in its address sent.
    if let Some(page) = state.0.pages.get(&slug) {
        own_address(&slug, page, Some(&key))?;
        if !visit.pages.iter().any(|seen| seen == &slug) {
            return Err(laravel::abort(403));
        }
        return page_submit(state, visit, page, (None, None), (parts, &mut request), next).await;
    }
    let resource = resource_of(state, &visit, &slug)?;
    if let Some(page) = state.0.resource_pages.get(&(slug.clone(), key.clone()))
        && page.record.is_none()
    {
        page_record(resource.as_ref(), page, None, &request).await?;
        return page_submit(state, visit, page, (None, None), (parts, &mut request), next).await;
    }
    // First of all, so nothing reads what came for a field the user isn't allowed.
    let withheld = resource.withheld_fields(&request)?;
    without_unsent(&mut request, withheld.clone());
    // Before the fields are read, so what others changed goes the same way as what was typed.
    let marked: Marked = request.validate().await?;
    let mut overtaken = match marked.marks {
        Some(marks) if next.is_none() => {
            merge_changes((state, &visit), resource.as_ref(), &mut request, &key, &marks).await?
        }
        _ => Vec::new(),
    };
    with_whole_morphs(&mut request, resource.as_ref(), Some(&key)).await?;
    let asked = resource.conditions(&request, true)?;
    let conditions = Conditions::sent(&mut request, asked).await?;
    without_empty_passwords(&mut request, resource.password_fields());
    let typed = as_the_input_struct_reads_it(&mut request, &resource_shapes(resource.as_ref()), (state, &visit.lang));
    let unsent = resource.unsent_fields(&request, true)?;
    without_unsent(&mut request, unsent);
    let sent: Sent = request.validate().await?;
    // Sent from a page opened from a related list that takes editing away, nothing is saved.
    if relation_limits(state, resource.as_ref(), sent.via.as_deref()).is_some_and(|limits| !limits.edit) {
        return Err(laravel::abort(403));
    }
    // An `update` that takes the list's record gets it, with the record in that list.
    let handler = (resource.as_ref(), Handler::Named("update"));
    let keys = [key.clone()];
    if let Some(parent) = parent_of(state, &visit, &request, handler, (sent.via.as_deref(), &keys)).await? {
        request.extensions_mut().insert(parent);
    }
    let picking = pick_target(
        state,
        &visit,
        &request,
        resource.as_ref(),
        (sent.pick_for.as_deref(), sent.pick_field.as_deref()),
        true,
    )?;
    let times = resource
        .exact_times(&request, &key, None, reader(state, &visit))
        .await?;
    with_exact_times(&mut request, &typed, times);
    let form = FormSent::Record(&key);
    let mut removed = crate::resource::Removed {
        fields: sent.remove,
        files: sent.drop,
        hidden: conditions
            .hide(&mut request, &typed, resource.as_ref(), form, reader(state, &visit))
            .await?,
        ..Default::default()
    };
    let mut picks = sent_picks(resource.as_ref(), &mut request).await?;
    let mut left_out = resource.unsent_fields(&request, true)?;
    left_out.extend(&removed.hidden);
    let mut rows = read_rows(&mut request, resource.as_ref(), form, &left_out, reader(state, &visit)).await?;
    removed.rows = std::mem::take(&mut rows.sent);
    if let Some(next) = next {
        // The rules may look at the fields the user isn't allowed: they hold what the record has.
        let own = resource.stand_ins(&request, Some(&key), visit.seen(state)).await?;
        put_stand_ins(&mut request, own);
        let check = resource
            .form_check(&request, Some(&key), reader(state, &visit).names())
            .await?;
        let refused = rows.and_refused(typed.refused());
        return check_ahead(next, &mut request, check, refused, (state, &visit.lang)).await;
    }
    overtaken.retain(|name| !removed.hidden.contains(name));
    let refused = match rows.and_refused(typed.refused()) {
        // Before anything else: the form drawn again carries the marks of what the record holds now.
        _ if !overtaken.is_empty() => {
            Some(said_of_changes((state, &visit), resource.as_ref(), &request, &key, &overtaken).await?)
        }
        Some(errors) => Some(errors),
        None => {
            let sent_as = (form, removed.hidden.as_slice());
            refused_picks(state, &visit, resource.as_ref(), &request, &picks, sent_as, |_| true).await?
        }
    };
    let saved = match refused {
        Some(errors) => Saved::Invalid(errors),
        None => {
            let picker = picking.as_ref().map(|picking| &picking.picker);
            // The struct gets the record's own values for the fields the user isn't allowed, only
            // now that all the user sent is checked.
            let own = resource.stand_ins(&request, Some(&key), visit.seen(state)).await?;
            put_stand_ins(&mut request, own);
            resource
                .update(&request, &key, removed, picker, visit.seen(state), &[])
                .await?
        }
    };
    if matches!(saved, Saved::Invalid(_)) {
        without_unsent(&mut request, withheld);
        typed.over(&mut picks);
        typed.put_back(&mut request);
        let script = from_script(&request);
        rows.put_back(&mut request, &mut picks, script);
        if !script {
            without_stored_secrets(&mut request, resource.as_ref(), Some(&key)).await?;
        }
    }
    let sending = Sending {
        picks: &picks,
        picking: picking.as_ref(),
        via: None,
    };
    answer(state, &visit, resource.as_ref(), &request, sending, saved, Some(&key)).await
}

/// Readies what was sent for a new record, the form's or a row's of an imported file, for the form's
/// input struct. The order matters.
pub(super) async fn ready_new<U>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    request: &mut Request,
) -> laravel::Result<(Conditions, Typed)> {
    // First of all, so nothing reads what came for a field the user isn't allowed.
    let withheld = resource.withheld_fields(request)?;
    without_unsent(request, withheld);
    with_whole_morphs(request, resource, None).await?;
    let asked = resource.conditions(request, false)?;
    let conditions = Conditions::sent(request, asked).await?;
    let typed = as_the_input_struct_reads_it(request, &resource_shapes(resource), (state, &visit.lang));
    let unsent = resource.unsent_fields(request, false)?;
    without_unsent(request, unsent);
    let empty = resource.stand_ins(request, None, visit.seen(state)).await?;
    put_stand_ins(request, empty);
    Ok((conditions, typed))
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
pub(super) fn by_kinds(
    request: &mut Request,
    kinds: Vec<(&'static str, Fills)>,
    (state, lang): (&State, &str),
) -> Typed {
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

/// A time sent as its record's form shows it, which nobody changed, as the record keeps it: the
/// box goes to the minute, and sent back as shown it would lose the seconds. Called before the
/// input struct reads the request, so its rules see what is saved; `typed` keeps what was sent.
pub(super) fn with_exact_times(request: &mut Request, typed: &Typed, times: Vec<form::ExactTime>) {
    if times.is_empty() {
        return;
    }
    let kept = Arc::clone(&typed.kept);
    request.transform_input(move |input| {
        let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        for time in &times {
            // Not sent, or left out of what came.
            let Some(read) = input.get(time.field) else {
                continue;
            };
            let sent = kept
                .iter()
                .find(|(field, _)| *field == time.field)
                .map_or(read, |(_, sent)| sent);
            if sent.as_str() != Some(time.shown.as_str()) {
                continue;
            }
            kept.push((time.field, Value::String(time.shown.clone())));
            input.insert(time.field.to_owned(), Value::String(time.exact.clone()));
        }
    });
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
pub(super) fn without_unsent(request: &mut Request, fields: Vec<&'static str>) {
    if fields.is_empty() {
        return;
    }
    request.transform_input(move |input| {
        for field in &fields {
            input.remove(*field);
        }
    });
}

/// The two fields of each morph-to as they name one record, before anything reads them: nothing
/// where no kind is chosen, nor where the record was picked among those of another kind, whose key
/// means another record; and what the record with the key `key` has, where the form says it is kept.
pub(super) async fn with_whole_morphs(
    request: &mut Request,
    resource: &dyn AnyResource,
    key: Option<&str>,
) -> laravel::Result<()> {
    let morphs = resource.morph_fields();
    if morphs.is_empty() {
        return Ok(());
    }
    let sent = sent_values(request).await?;
    let mut changed = Vec::new();
    for (kind_field, field) in morphs {
        // One sent empty is none by now; a list or anything else that isn't a kind is none too.
        let kind = sent.get(kind_field).map(|kind| sent_text(kind).unwrap_or_default());
        let Some(kind) = kind else {
            // The key alone is one of the record's own kind.
            if let Some(key) = key.filter(|_| sent.contains_key(field)) {
                let own = resource.stored(request, key, kind_field).await?;
                changed.push((kind_field, own.unwrap_or_default()));
            }
            continue;
        };
        if kind == form::KEPT {
            for name in [kind_field, field] {
                let own = match key {
                    Some(key) => resource.stored(request, key, name).await?,
                    None => None,
                };
                changed.push((name, own.unwrap_or_default()));
            }
            continue;
        }
        let picked_for = sent.get(form::PICKED_KIND).and_then(|kinds| kinds.get(field));
        let other_kind = picked_for.and_then(sent_text).is_some_and(|picked| picked != kind);
        // A browser leaves out a required select with nothing chosen: the record's own key, which
        // may be of another kind, doesn't stand in for it.
        if kind.is_empty() || other_kind || !sent.contains_key(field) {
            changed.push((field, String::new()));
        }
    }
    if !changed.is_empty() {
        request.transform_input(move |input| {
            for (name, value) in &changed {
                let value = match value.is_empty() {
                    true => Value::Null,
                    false => Value::from(value.as_str()),
                };
                input.insert((*name).to_owned(), value);
            }
        });
    }
    Ok(())
}

/// Puts in what the input struct gets for the fields the user isn't allowed.
fn put_stand_ins(request: &mut Request, own: crate::resource::StartValues) {
    if own.is_empty() {
        return;
    }
    request.transform_input(move |input| {
        input.extend(own.clone());
    });
}

/// The key of what is wrong with a value the user isn't shown.
const WITHHELD_KEY: &str = "_withheld";

/// What is wrong as the user reads it: of each field by its label, in their language, without a word
/// of the fields they aren't allowed.
pub(super) fn for_reader(
    state: &State,
    lang: &str,
    (resource, request): (&dyn AnyResource, &Request),
    errors: InvalidInput,
    labels: &[(std::borrow::Cow<'static, str>, crate::i18n::Label)],
) -> laravel::Result<InvalidInput> {
    if errors.is_empty() {
        return Ok(errors);
    }
    let errors = without_withheld(state, lang, (resource, request), errors)?;
    Ok(crate::i18n::relabel(errors, labels, &state.0.i18n, lang))
}

/// What is wrong, without a word of the fields the user isn't allowed: a rule's message may say
/// their value. That one of them is wrong is said of the form as a whole.
pub(super) fn without_withheld(
    state: &State,
    lang: &str,
    (resource, request): (&dyn AnyResource, &Request),
    errors: InvalidInput,
) -> laravel::Result<InvalidInput> {
    let withheld = resource.withheld_fields(request)?;
    let of_withheld = |key: &str| withheld.contains(&key.split('.').next().unwrap_or(key));
    if !errors.errors().keys().any(|key| of_withheld(key)) {
        return Ok(errors);
    }
    let mut said = InvalidInput::new();
    for (key, messages) in errors.errors().iter().filter(|(key, _)| !of_withheld(key)) {
        for message in messages {
            said.add(key.clone(), message.clone());
        }
    }
    let message =
        "This record can't be saved: a value you can't see here breaks one of its rules. Ask someone who can see it.";
    said.add(WITHHELD_KEY, state.0.i18n.get(lang, message, &[]));
    Ok(said)
}

/// What is wrong with what a morph-to's record is, said at the field that draws both, once.
pub(super) fn of_whole_morphs(errors: InvalidInput, morphs: &[(&'static str, &'static str)]) -> InvalidInput {
    let key_of = |name: &str| morphs.iter().find(|(kind, _)| *kind == name).map(|(_, key)| *key);
    if !errors.errors().keys().any(|name| key_of(name).is_some()) {
        return errors;
    }
    let mut said = InvalidInput::new();
    for (name, messages) in errors.errors() {
        let name = match key_of(name) {
            Some(key) if errors.errors().contains_key(key) => continue,
            Some(key) => key,
            None => name.as_str(),
        };
        for message in messages {
            said.add(name, message.clone());
        }
    }
    said
}

/// The form that sent the values its conditions are read from.
#[derive(Clone, Copy)]
pub(super) enum FormSent<'a> {
    /// The form for a new record, filled from the record with the key `copy` when it is a copy.
    New { copy: Option<&'a str> },
    /// The form for the record with this key.
    Record(&'a str),
    /// An action's form, which sends every field it shows.
    Action,
}

impl<'a> FormSent<'a> {
    /// The form of the record `key`, else the one for a new record, a copy of `copy` when given.
    pub(super) const fn of(key: Option<&'a str>, copy: Option<&'a str>) -> Self {
        match key {
            Some(key) => Self::Record(key),
            None => Self::New { copy },
        }
    }

    /// The key of the record whose form it is.
    pub(super) const fn record(self) -> Option<&'a str> {
        match self {
            Self::Record(key) => Some(key),
            Self::New { .. } | Self::Action => None,
        }
    }
}

/// The fields a form shows only while another field holds some value, with what was sent for
/// those others, as typed: their conditions compare that, not what a kind made of it.
pub(super) struct Conditions {
    all: Vec<Condition>,
    sent: serde_json::Map<String, Value>,
}

impl Conditions {
    /// `all`, for a record's form of which only `changes` were sent, the fields with their new
    /// values: the others hold what the record has.
    pub(super) fn of_changes(all: Vec<Condition>, changes: &[(&'static str, Value)]) -> Self {
        let sent = changes
            .iter()
            .map(|(field, value)| ((*field).to_owned(), value.clone()));
        Self {
            all,
            sent: sent.collect(),
        }
    }

    /// `all`, read from the request before anything rewrites it.
    pub(super) async fn sent(request: &mut Request, all: Vec<Condition>) -> laravel::Result<Self> {
        let sent = if all.is_empty() {
            serde_json::Map::new()
        } else {
            sent_values(request).await?
        };
        Ok(Self { all, sent })
    }

    /// Leaves out of the request what came for the fields hidden as the form was sent, which the
    /// script doesn't send, and answers with them: a value sent for one anyway never reaches the
    /// input struct, nor does what its kind says of it. Called after the other rewrites, which may
    /// put a field back.
    pub(super) async fn hide(
        &self,
        request: &mut Request,
        typed: &Typed,
        resource: &dyn AnyResource,
        form: FormSent<'_>,
        reader: Reader<'_>,
    ) -> laravel::Result<Vec<&'static str>> {
        let mut values = std::collections::HashMap::new();
        for condition in &self.all {
            let other = condition.other;
            let value = match (condition.from, self.sent.get(other), form) {
                (form::From::Sent, Some(sent), _) => condition.compared(sent),
                // Not sent for a record, the field keeps what the record has.
                (form::From::Sent, None, FormSent::Record(_)) | (form::From::Shown, _, _) => {
                    started_with(resource, request, form, other, reader)
                        .await?
                        .unwrap_or_default()
                }
                _ => String::new(),
            };
            values.insert(other, value);
        }
        let hidden: Vec<(&'static str, Option<Value>)> = form::hidden(&self.all, &values)
            .into_iter()
            .filter(|condition| condition.sent)
            .map(|condition| (condition.field, condition.empty.clone()))
            .collect();
        let names: Vec<&'static str> = hidden.iter().map(|(field, _)| *field).collect();
        if !hidden.is_empty() {
            typed.forgive(&names);
            request.transform_input(move |input| {
                for (field, empty) in &hidden {
                    input.remove(*field);
                    if let Some(empty) = empty {
                        input.insert((*field).to_owned(), empty.clone());
                    }
                }
            });
        }
        Ok(names)
    }
}

/// What the form started the field `name` with, as its box shows it: for a record also one its
/// form doesn't show, which holds what the record has.
pub(super) async fn started_with(
    resource: &dyn AnyResource,
    request: &Request,
    form: FormSent<'_>,
    name: &str,
    reader: Reader<'_>,
) -> laravel::Result<Option<String>> {
    Ok(match form {
        FormSent::Record(key) => match resource.shown_value(request, key, name, reader).await? {
            Some(value) => Some(value),
            None => resource.stored(request, key, name).await?,
        },
        FormSent::New { copy: Some(key) } => resource.shown_value(request, key, name, reader).await?,
        FormSent::New { copy: None } => form::every_field(&resource.new_form(request, reader).await?)
            .find(|field| field.name == name)
            .map(|field| field.value.clone()),
        FormSent::Action => None,
    })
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

/// Whether the script sent the form, from a dialog or from its page, and puts the answer in place.
fn from_script(request: &Request) -> bool {
    from_dialog(request) || from_page_script(request)
}

/// Before a form goes back to its page through the session, without the script: the encrypted
/// values of its record, with the key `key` (the one a copy is made from), that it sent unchanged
/// are left out. The page shows them from the record, and the session never keeps them in plain
/// text.
pub(super) async fn without_stored_secrets(
    request: &mut Request,
    resource: &dyn AnyResource,
    key: Option<&str>,
) -> laravel::Result<()> {
    let Some(key) = key else {
        return Ok(());
    };
    let secrets = resource.encrypted_values(request, key).await?;
    if secrets.is_empty() {
        return Ok(());
    }
    request.transform_input(move |input| {
        for (field, secret) in &secrets {
            // A box of several lines sends its breaks as CR LF.
            let sent = input.get(*field).and_then(Value::as_str);
            if sent.is_some_and(|sent| sent.replace('\r', "") == secret.replace('\r', "")) {
                input.remove(*field);
            }
        }
    });
    Ok(())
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
            // A form that didn't send the rows of a has-many, nor that it showed any, has nothing
            // to say about them.
            let shown = input.get(form::SHOWN).and_then(|shown| shown.get(*field));
            if matches!(shape, form::ListShape::Records { .. }) && !input.contains_key(*field) && shown.is_none() {
                continue;
            }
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

    /// Forgets what the kinds of `fields` couldn't read: those fields are hidden, so nothing is
    /// wrong with them.
    fn forgive(&self, fields: &[&'static str]) {
        self.refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(field, _)| !fields.contains(field));
    }

    /// `sent`, read from the request after the fields' kinds, with what was typed in place of what
    /// they made of it: what the form drawn again shows.
    fn over(&self, sent: &mut serde_json::Map<String, Value>) {
        for (field, typed) in self.kept.lock().unwrap_or_else(PoisonError::into_inner).iter() {
            if let Some(sent) = sent.get_mut(*field) {
                *sent = typed.clone();
            }
        }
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
            let errors = for_reader(state, &visit.lang, (resource, request), errors, &labels)?;
            Saved::Invalid(of_whole_morphs(errors, &resource.morph_fields()))
        }
        saved => saved,
    };
    let sent: Sent = request.validate().await?;
    let back = back_on(state, resource, request, sent.back.as_deref());
    let dialog = from_dialog(request);
    let script = from_script(request);
    match (saved, picking) {
        (Saved::Missing, _) => Err(laravel::abort(404)),
        // Turned into what is wrong at its field by the route that created it.
        (Saved::Outside(_), _) => Err(laravel::abort(422)),
        (Saved::Invalid(errors), picking) if script => {
            let again = FormAgain {
                key,
                picks,
                picking,
                via,
                copied: (sent.replicate, sent.except),
                back: &back,
                autofocus: true,
            };
            let (template, data) = form_again(state, visit, resource, request, again).await?;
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
                after_save(state, resource, request, &saved, key.is_some(), sent.via.as_deref())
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
/// page of its own the user may open, or the user may not change it. Saved from a related list,
/// `via`, the record opens in that list, whose limits hold on its pages too.
async fn after_save(
    state: &State,
    resource: &dyn AnyResource,
    request: &Request,
    saved: &str,
    editing: bool,
    via: Option<&str>,
) -> laravel::Result<Option<String>> {
    let limits = relation_limits(state, resource, via);
    let may_edit = limits.as_ref().is_none_or(|limits| limits.edit);
    let panel = if editing {
        state.0.after_update
    } else {
        state.0.after_create
    };
    let slug = &resource.info().slug;
    let next = match resource.after_save(editing).unwrap_or(panel) {
        AfterSave::View if resource.may_view_record(request, saved).await? => view_url(state, slug, saved),
        AfterSave::Edit if may_edit && resource.may_update(request, saved).await? => Some(edit_url(state, slug, saved)),
        _ => None,
    };
    Ok(next.map(|url| with_via(&url, limits.as_ref())))
}

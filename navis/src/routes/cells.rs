//! One cell of a table changed in place: saved as the record's form would be, sent with that one
//! change.

use super::*;

/// What a cell sends besides its value: the page to come back to, and the related list it is in.
#[laravel::input]
#[validate(anyone)]
struct CellSent {
    #[serde(default)]
    back: Option<String>,
    #[serde(default, rename = "_via")]
    via: Option<String>,
}

/// `POST {panel}/{resource}/{key}/_cells/{column}`: saves the record with `value` in that column.
/// The input struct gets what the record's form would send with nothing changed, with the new value
/// in its place, so every rule of the form holds; that column alone is then written.
pub(crate) async fn cell<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, key, column)): Address<(String, String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (_, mut request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?.as_ref();
    let Some(column) = resource.cell_column(&request, &column).await? else {
        return Err(laravel::abort(404));
    };
    let sent: CellSent = request.validate().await?;
    let via = sent_via(&state, sent.via.as_deref(), sent.back.as_deref());
    let limits = relation_limits(&state, resource, via.as_deref());
    if limits.as_ref().is_some_and(|limits| !limits.edit) {
        return Err(laravel::abort(403));
    }
    // An `update` that takes the list's record gets it, as from the form.
    let handler = (resource, Handler::Named("update"));
    let keys = [key.clone()];
    if let Some(parent) = parent_of(&state, &visit, &request, handler, (via.as_deref(), &keys)).await? {
        request.extensions_mut().insert(parent);
    }
    let Some(value) = sent_values(&mut request).await?.remove("value") else {
        return Err(laravel::abort(422));
    };
    let change = [(column, value)];
    let Some(saved) = save_change(&state, &visit, &mut request, resource, &key, &change, None).await? else {
        return Err(laravel::abort(403));
    };
    let back = back_on(&state, resource, &request, sent.back.as_deref());
    let script = request.header("hx-request") == Some("true");
    match saved {
        Saved::Missing | Saved::Outside(_) => Err(laravel::abort(404)),
        Saved::Done(..) if script => {
            // The script asks for the list again, as it is shown by then.
            let notices = sent_notices(&state.0, &request, Vec::new());
            with_notices(&state.0, &request, StatusCode::NO_CONTENT.into_response(), notices).await
        }
        Saved::Done(..) => {
            let notice = Notice::new(Color::Success, state.0.i18n.get(&visit.lang, "Saved", &[]));
            back_with(&state.0, &request, vec![notice], back).await
        }
        Saved::Invalid(errors) => {
            let mut wrong = Wrong::of(&state, &visit, (resource, &request), column, errors)?;
            if let Some(notice) = wrong.others.as_mut().filter(|_| wrong.in_form) {
                let mut query = form_urlencoded::Serializer::new(String::new());
                query.append_pair("back", &back);
                let url = format!("{}?{}", edit_url(&state, &slug, &key), query.finish());
                notice.link = Some((
                    state.0.i18n.get(&visit.lang, "Open the form", &[]),
                    with_via(&url, limits.as_ref()),
                ));
            }
            if !script {
                let own = wrong.own.into_iter().map(|said| Notice::new(Color::Danger, said));
                return back_with(&state.0, &request, own.chain(wrong.others).collect(), back).await;
            }
            let error = if wrong.own.is_empty() {
                state.0.i18n.get(&visit.lang, "Not saved", &[])
            } else {
                wrong.own.join(" ")
            };
            let response = view(
                "navis::partials.cell-error",
                serde_json::json!({ "lang": visit.lang, "error": error }),
            )
            .into_response()
            .with_status(StatusCode::UNPROCESSABLE_ENTITY);
            with_notices(&state.0, &request, response, wrong.others.into_iter().collect()).await
        }
    }
}

/// Saves the record with the key `key` with the values of `changes` in their columns: the input
/// struct gets what the record's form would send with nothing changed, with the new values in their
/// place, so every rule of the form holds; those columns alone are then written. `None` when the
/// form hides one of the fields for what the record holds.
///
/// With `moved`, the columns no two records share, the request is of another record's list, and the
/// values name the record picked: it must be one the form's field offers, and what the record holds
/// in the fields that wait for that one must still fit.
pub(super) async fn save_change<U>(
    state: &State,
    visit: &Visit<U>,
    request: &mut Request,
    resource: &dyn AnyResource,
    key: &str,
    changes: &[(&'static str, Value)],
    moved: Option<&[&'static str]>,
) -> laravel::Result<Option<Saved>> {
    let columns: Vec<&'static str> = changes.iter().map(|(column, _)| *column).collect();
    let (hidden, refused) = match lay_change(
        state,
        visit,
        request,
        resource,
        key,
        changes,
        (moved.is_some(), moved.unwrap_or_default()),
    )
    .await?
    {
        Laid::Missing => return Ok(Some(Saved::Missing)),
        Laid::Ready(hidden, refused) => (hidden, refused),
    };
    if columns.iter().any(|column| hidden.contains(column)) {
        return Ok(None);
    }
    if let Some(errors) = refused {
        return Ok(Some(Saved::Invalid(errors)));
    }
    let removed = crate::resource::Removed {
        hidden,
        ..Default::default()
    };
    let saved = resource.update(request, key, removed, None, visit.seen(state), &columns);
    Ok(Some(saved.await?))
}

/// Makes `request` the one the record's form would send with `changes` made in it. `unique` are the
/// columns no two records share, for a request whose address doesn't name the record: those the
/// changes leave as they are aren't said to be taken by the record itself.
pub(super) async fn lay_change<U>(
    state: &State,
    visit: &Visit<U>,
    request: &mut Request,
    resource: &dyn AnyResource,
    key: &str,
    changes: &[(&'static str, Value)],
    (picked, unique): (bool, &[&'static str]),
) -> laravel::Result<Laid> {
    let Some(mut form) = resource.form_of_record(request, key, visit.seen(state)).await? else {
        return Ok(Laid::Missing);
    };
    let changed = |column: &str| changes.iter().find(|(changed, _)| *changed == column);
    let same = |column: &&'static str| {
        changed(column).is_none_or(|(_, value)| form.get(*column).is_some_and(|own| plain(own) == plain(value)))
    };
    let unchanged: Vec<&'static str> = unique.iter().copied().filter(same).collect();
    if !unchanged.is_empty() {
        request.extensions_mut().insert(crate::form::Unchanged(unchanged));
    }
    form.extend(
        changes
            .iter()
            .map(|(column, value)| ((*column).to_owned(), value.clone())),
    );
    let columns: Vec<&'static str> = changes.iter().map(|(column, _)| *column).collect();
    request.transform_input(move |input| *input = form.clone());

    let kind = resource
        .field_kinds()
        .into_iter()
        .filter(|(field, _)| columns.contains(field));
    let typed = by_kinds(request, kind.collect(), (state, &visit.lang));
    let conditions = Conditions::of_changes(resource.conditions(request, true)?, changes);
    let form = FormSent::Record(key);
    let hidden = conditions
        .hide(request, &typed, resource, form, reader(state, visit))
        .await?;
    let mut refused = typed.refused();
    if picked && refused.is_none() {
        let sent = sent_values(request).await?;
        refused = refused_picks(state, visit, resource, request, &sent, (form, &hidden)).await?;
        // What else the record holds is as it was, offered today or not.
        let waits = resource.waits(request, true)?;
        let concerns = |field: &str| {
            columns.contains(&field)
                || waits
                    .iter()
                    .any(|wait| wait.field == field && columns.contains(&wait.other))
        };
        refused = refused
            .map(|errors| {
                let said = errors.errors().iter().filter(|(field, _)| concerns(field));
                said.flat_map(|(field, messages)| messages.iter().map(move |message| (field, message)))
                    .fold(InvalidInput::new(), |errors, (field, message)| {
                        errors.with(field.clone(), message.clone())
                    })
            })
            .filter(|errors| !errors.is_empty());
    }
    Ok(Laid::Ready(hidden, refused))
}

/// A value as a form sends it, to be compared with another.
fn plain(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        value => value.to_string(),
    }
}

/// What stands in the way of a change laid over what a record's form holds.
pub(super) enum Laid {
    /// There is no such record.
    Missing,
    /// The fields hidden by what others hold, and what is wrong with the values changed.
    Ready(Vec<&'static str>, Option<InvalidInput>),
}

/// Why a record with one value changed wasn't saved, in the reader's language.
pub(super) struct Wrong {
    /// What is wrong with that value.
    own: Vec<String>,
    /// What is wrong elsewhere in the record, each field by its label.
    pub(super) others: Option<Notice>,
    /// The record's form shows what to change there.
    pub(super) in_form: bool,
}

impl Wrong {
    pub(super) fn of<U>(
        state: &State,
        visit: &Visit<U>,
        (resource, request): (&dyn AnyResource, &Request),
        column: &str,
        errors: InvalidInput,
    ) -> laravel::Result<Self> {
        let i18n = &state.0.i18n;
        let errors = without_withheld(state, &visit.lang, (resource, request), errors)?;
        let labels = resource.field_labels(&reader(state, visit).names());
        let errors = crate::i18n::relabel(errors, &labels, i18n, &visit.lang);
        let (mut own, mut others, mut in_form) = (Vec::new(), Vec::new(), false);
        for (key, said) in errors.errors() {
            let field = key.split('.').next().unwrap_or(key);
            if field == column {
                own.extend(said.iter().cloned());
                continue;
            }
            // By its label too: a rule's own message may not name the field. One kept from the
            // user has none here.
            let label = labels.iter().find(|(name, _)| *name == field);
            in_form |= label.is_some();
            others.extend(said.iter().map(|message| match label {
                Some((_, label)) => format!("{}: {message}", label.text),
                None => message.clone(),
            }));
        }
        let others = (!others.is_empty()).then(|| {
            let title = "Not saved: another field of this record needs a change first.";
            let mut notice = Notice::new(Color::Danger, i18n.get(&visit.lang, title, &[]));
            notice.body = Some(others.join(" "));
            notice
        });
        Ok(Self { own, others, in_form })
    }
}

//! Pickers: the records a field offers, filtered and paged, and the page a pick is made on.

use super::*;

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
    let Some((model, owner)) = resource.records_filter(&request, &filter)? else {
        return Err(laravel::abort(404));
    };
    let picker = form::Picker {
        related: form::PickedFrom::Model(model),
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
        row: None,
        back,
        waits_for: Vec::new(),
        with: Vec::new(),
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
    /// For a field of a has-many's rows: the key of the row's record.
    row: Option<String>,
    back: Option<String>,
}

/// `GET {panel}/pick/{resource}/{field}`: a page of the records the form's field `field` may
/// pick, searched by the related resource's search, among those the user sees there and the
/// field offers. A script gets the `<option>`s, and a header with the next page when there is
/// one; without the script it is a page whose records lead back to the form with the pick.
///
/// Allowed when the user sees the related resource and may create a record of the form's
/// resource, or change the record `key` names. A field of a has-many's rows is
/// `lines.product_id`, for a user who may also change the record `row` names, or create one.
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
    let in_rows = form::RowField::of(&field);
    if in_rows.is_none() && !resource.picker_fields(&request)?.contains(&field.as_str()) {
        return Err(laravel::abort(404));
    }
    let key = query.key.as_deref().filter(|key| !key.is_empty());
    let allowed = match key {
        Some(key) => resource.may_update(&request, key).await?,
        None => resource.may_create(&request).await?.allowed(),
    };
    if !allowed {
        return Err(laravel::abort(403));
    }
    // What the form holds in the fields this one waits for.
    let waits_for = waits_for(&request);
    let sent = waits_for
        .iter()
        .map(|(name, value)| (name.clone(), Value::from(value.as_str())))
        .collect();
    let given = given_to(resource.as_ref(), &field, &request, &sent, key, reader(&state, &visit)).await?;
    let row = query.row.as_deref().filter(|row| !row.is_empty());
    let picker = match in_rows {
        Some(field) => {
            let reader = reader(&state, &visit);
            resource.row_picker(&request, field, (key, row), reader).await?
        }
        None => match resource.picker(&request, &field, state.0.pickers, given.as_deref())? {
            Some(picker) => picker,
            None => return Err(laravel::abort(404)),
        },
    };
    let related = picked_resource(&state, &visit, &picker)?;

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
        Some(back)
            if !scripted && picker.creatable && related.has_form() && related.may_create(&request).await?.allowed() =>
        {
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
    let labelled = in_rows.map_or_else(|| field.clone(), |field| format!("{}.*.{}", field.list, field.name));
    let label = resource
        .field_labels(&names)
        .into_iter()
        .find(|(name, _)| *name == labelled)
        .map(|(_, label)| label.text);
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
        row,
        back,
        // A record is picked with what it is: the form may have lost what it held.
        with: waits_for
            .iter()
            .filter(|_| picker.is_morph())
            .take(1)
            .map(|(name, value)| (format!("_picked[{name}]"), value.clone()))
            .collect(),
        waits_for,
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
    let Some(related) = picker.resource(&state.0.resources) else {
        return Err(laravel::abort(404));
    };
    if !visit.resources.iter().any(|visible| *visible == related.info().slug) {
        return Err(laravel::abort(403));
    }
    Ok(Arc::clone(related))
}

/// What a pick address is asked for, and what its page links to besides its records.
pub(super) struct PickPage<'a> {
    /// The words to search, as sent.
    pub(super) search: Option<&'a str>,
    /// Counted from 1.
    pub(super) page: Option<u64>,
    /// The resource whose table or form the page picks for, lit in the menu.
    pub(super) slug: &'a str,
    /// The pick address itself, which the search and the pages go to.
    pub(super) action: String,
    /// The record whose form the pick is for, kept in the page's links.
    pub(super) key: Option<&'a str>,
    /// The record of the row of that form the pick is for, kept too.
    pub(super) row: Option<&'a str>,
    /// The table or form to go back to, already checked to be the one the page picks for.
    pub(super) back: Option<&'a str>,
    /// What the form holds in the fields the one picked for waits for, by name, kept in the page's
    /// links.
    pub(super) waits_for: Vec<(String, String)>,
    /// The name the picked record's key is added to `back` under.
    pub(super) sent_as: String,
    /// What is added to `back` besides.
    pub(super) with: Vec<(String, String)>,
    /// The "Create …" link, when the page offers one.
    pub(super) create: Option<Value>,
    /// The page's heading, else the related resource's plural.
    pub(super) heading: Option<String>,
    /// The line over the records, saying what picking one does.
    pub(super) hint: String,
    /// The way back, as breadcrumbs: each a label and, but for the last, an address.
    pub(super) crumbs: Vec<(String, Option<String>)>,
}

/// The last page of records a pick address answers with: past it no database counts the rows to
/// skip.
const LAST_PICK_PAGE: u64 = 1_000_000;

/// What a pick address answers, once it knows what `picker` may pick from `related`: the
/// records matching the words searched, 20 a page. A script gets the `<option>`s, and
/// `Navis-Pick-Next` when another page follows; without it the answer is a page with a search,
/// the pages, and each record a link back to `back` with its key added.
pub(super) async fn pick_answer<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    related: &dyn AnyResource,
    picker: &form::Picker,
    shown: PickPage<'_>,
) -> laravel::Result<Response> {
    let search = shown.search.unwrap_or("").trim().chars().take(100).collect::<String>();
    let page = shown.page.unwrap_or(1).clamp(1, LAST_PICK_PAGE);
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
                .extend_pairs(&shown.with)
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
        if let Some(row) = shown.row {
            pairs.append_pair("row", row);
        }
        if let Some(back) = shown.back {
            pairs.append_pair("back", back);
        }
        for (name, value) in &shown.waits_for {
            pairs.append_pair(&format!("_for[{name}]"), value);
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
        "row": shown.row,
        "back": shown.back,
        "waits_for": shown.waits_for,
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
    pub(super) back: Option<String>,
    /// The related list of another record the new record is created from, such as
    /// `customers/5/orders`.
    pub(super) via: Option<String>,
    /// The form whose picker the new record is for, and the picker's field.
    pub(super) pick_for: Option<String>,
    pub(super) pick_field: Option<String>,
    /// The related list whose tab is open under a record's form, by its relation's name.
    pub(super) related: Option<String>,
    /// The record the form for a new record copies: [`crate::url::replicate`].
    pub(super) replicate: Option<String>,
    /// The columns the copy leaves out, by name, joined by commas.
    pub(super) except: Option<String>,
}

/// A form whose picker a related record is created or changed for.
pub(crate) struct PickTarget {
    /// The form's address, such as `/admin/orders/5/edit`.
    form: String,
    pub(super) field: String,
    pub(super) picker: form::Picker,
    /// Where the related form goes back to without the script: the picker's own page, which a
    /// form creating a record came from.
    pub(super) pick_page: String,
}

impl PickTarget {
    /// What the related form keeps about its target.
    pub(super) fn view(&self) -> Value {
        serde_json::json!({ "for": self.form, "field": self.field, "page": self.pick_page })
    }

    /// The form again, with the record picked.
    pub(super) fn picked(&self, value: &str) -> String {
        let pair: String = form_urlencoded::Serializer::new(String::new())
            .append_pair(&format!("_picked[{}]", self.field), value)
            .finish();
        format!("{}?{pair}", self.form)
    }
}

/// The form at `form` (its address) with a picker `field` of `related`'s records that creates
/// them, or changes them when `editing`, among the resources the user sees; `None` when
/// anything about it is off, such as a field the user of `request` isn't allowed.
pub(super) fn pick_target<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    related: &dyn AnyResource,
    (form, field): (Option<&str>, Option<&str>),
    editing: bool,
) -> laravel::Result<Option<PickTarget>> {
    let (Some(form), Some(field)) = (form, field) else {
        return Ok(None);
    };
    let Some((slug, key)) = form_at(state, form).filter(|(slug, _)| visit.resources.contains(slug)) else {
        return Ok(None);
    };
    let picker = match state.0.resources.get(&slug) {
        Some(resource) => resource.picker(request, field, state.0.pickers, None)?,
        None => None,
    };
    let Some(picker) = picker.filter(|picker| {
        let allowed = if editing { picker.editable } else { picker.creatable };
        picker.related == form::PickedFrom::Model(related.info().model) && allowed
    }) else {
        return Ok(None);
    };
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
    Ok(Some(PickTarget {
        form,
        field: field.to_owned(),
        picker,
        pick_page,
    }))
}

/// The resource, by its address, and the record, none for a new one, whose form is at `form`.
fn form_at(state: &State, form: &str) -> Option<(String, Option<String>)> {
    let rest = local_part(form).strip_prefix(&state.0.url("/"))?;
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    match rest.split('/').collect::<Vec<_>>().as_slice() {
        [slug, "create"] => Some(((*slug).to_owned(), None)),
        [slug, key, "edit"] => {
            let key = form_urlencoded::parse(format!("k={key}").as_bytes())
                .next()
                .map(|(_, key)| key.into_owned())?;
            Some(((*slug).to_owned(), Some(key)))
        }
        _ => None,
    }
}

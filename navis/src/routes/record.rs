//! A record's own page: its header, its neighbours, its actions, its cards and lists.

use super::*;

/// The cards and related lists under a record's form or values, at their first page.
pub(super) async fn cards_and_lists<U: PanelUser>(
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
    let visit = match enter_page(&auth, &state, &request).await? {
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
    let limits = relation_limits(&state, resource.as_ref(), query.via.as_deref());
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
    let window = window_view(
        &state,
        &visit.lang,
        resource.as_ref(),
        WindowOf::Record,
        Some(page.title.clone()),
    );
    window_shown(&mut data, window, dialog);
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
        let mut blocks = serde_json::to_value(crate::block::form_blocks(form, state.0.form_columns.count(), false))?;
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
        rights: (&page.editable, &page.deletable),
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
            editable: page.editable.allowed(),
        };
        cards_and_lists(&state, &visit, &request, shown, page.lists).await?
    };
    if !dialog {
        let place = (crate::screen::Which::Record, Some(&page.record));
        place_blocks(&state, &visit, resource.as_ref(), place, &request, &mut data).await?;
        let back = listed.then_some(back.as_str());
        data["record_tabs"] = record_tabs(
            &state,
            &visit,
            resource.as_ref(),
            &key,
            &request,
            ("view", back, limits.as_ref()),
        )
        .await?;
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
pub(super) struct HeaderOf<'a> {
    pub(super) key: &'a str,
    pub(super) title: &'a str,
    pub(super) record: &'a crate::resource::Record,
    pub(super) rights: (&'a Answer, &'a Answer),
    pub(super) limits: Option<&'a RelationLimits>,
}

/// A record's header, the same on its own page, in its dialog and on the pages the application
/// wrote for it: Edit and Delete as the user may, and the row actions offered on the record.
/// `back` is the table the page was opened from, where a delete leads, and `here` the page
/// itself, which its actions come back to.
#[allow(clippy::too_many_arguments)]
pub(super) async fn record_header<U>(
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
    let withheld = refusal::no();
    if let Some(limits) = of.limits {
        if !limits.edit {
            editable = &withheld;
        }
        if !limits.delete {
            deletable = &withheld;
        }
        data["via"] = Value::from(limits.via.clone());
    }
    data["edit"] = if !refusal::is_plain(editable) {
        let url = with_via(&edit_url(state, slug, of.key), of.limits);
        serde_json::json!({ "url": url, "attrs": opener(&url, resource.place(true)), "refused": why(state, &visit.lang, editable) })
    } else {
        Value::Null
    };
    if !refusal::is_plain(deletable) {
        data["delete"] = serde_json::json!({
            "url": state.0.url(&format!("/{slug}/actions/delete")),
            "key": of.key,
            "question": state.0.i18n.get(&visit.lang, "Delete :title?", &[("title", of.title.to_owned())]),
            "refused": why(state, &visit.lang, deletable),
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

/// Where a record's page was opened from, as `back` or the page before it says, such as the page a
/// list of records is on, and whether that is the resource's table, whose records on either side the page then leads to. Reached from a
/// page of the same record, such as after one of its actions or from another of its tabs, the
/// page leads back where that one was opened from, never to itself.
pub(super) fn opened_from(
    state: &State,
    resource: &dyn AnyResource,
    key: &str,
    back: Option<&str>,
    request: &Request,
) -> (String, bool) {
    let table = state.0.url(&format!("/{}", resource.info().slug));
    let own_key = crate::table::list::encode_segment(key);
    // A page the address names, or the one under a dialog, is any page of the panel.
    let mut named = back.is_some() || from_dialog(request);
    let source = match back.or_else(|| came_from(request)) {
        Some(source) if any_record_page_key(state, &table, local_part(source)) == Some(&own_key) => {
            named = true;
            back_of(local_part(source))
        }
        source => source.map(str::to_owned),
    };
    let source = source.as_deref();
    let page = source
        .filter(|_| named)
        .and_then(|source| page_of_lists(state, request, source));
    let back = page.unwrap_or_else(|| back_to(state, resource, source));
    let listed =
        source.map(local_part) == Some(back.as_str()) && (back == table || back.starts_with(&format!("{table}?")));
    (back, listed)
}

/// How a record's page walks the table it was opened from: the record's key, that table
/// (`back`), where the records on either side open, and the address of the same page of
/// another record.
pub(super) struct Walk<'a> {
    pub(super) key: &'a str,
    pub(super) back: &'a str,
    pub(super) open_in: Place,
    pub(super) page_of: &'a (dyn Fn(&str) -> Option<String> + Sync),
}

/// The records before and after a record in the table its page was opened from, in that
/// table's search, filters, sort and page, each leading back to that table.
pub(super) async fn neighbours<U>(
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
    let (found, list) = resource.neighbours(request, walk.key, &list, &cx).await?;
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
pub(super) async fn record_actions<U>(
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

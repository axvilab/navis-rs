//! Related lists and cards under a record, and a related list's own page.

use super::*;

use crate::resource::{AttachBy, OfLine};

/// Which related list to draw, of which record, and where.
struct RelatedAt<'a> {
    /// The resource of the record whose list it is.
    parent: &'a dyn AnyResource,
    /// The record's key.
    key: &'a str,
    base: ListBase,
    /// What the address asks of the list: search, sort, filters, page.
    list_state: &'a ListState,
    /// Drawn on the record's form rather than on the list's own page.
    embedded: bool,
    /// Where its rows' actions and forms come back to.
    back: &'a str,
    /// The record picked to link, without the script: the list's own page shows it ready.
    picked: Option<&'a str>,
    /// The user may change the record, so the list may add records to it.
    editable: bool,
}

/// A related list of a record, as its section draws it; `None` when the user doesn't see the
/// related resource.
async fn related_view<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    at: RelatedAt<'_>,
) -> laravel::Result<Option<Value>> {
    let RelatedAt {
        parent,
        key,
        base,
        list_state,
        embedded,
        back,
        picked,
        editable,
    } = at;
    let Ok(Some(child)) = crate::resource::of_model(&state.0.resources, base.list.related) else {
        return Ok(None);
    };
    let info = child.info();
    if !visit.resources.contains(&info.slug) {
        return Ok(None);
    }
    let i18n = &state.0.i18n;
    let parent_slug = &parent.info().slug;
    let relation = base.list.relation;
    let url = state.0.url(&format!("/{}", info.slug));
    let here = related_url(state, parent_slug, key, relation);
    let plural = info.plural(i18n, &visit.lang);
    let choices = Choices::parse(request.cookie(&columns::cookie_name(&info.slug)).as_deref());
    let cx = ViewContext {
        lang: &visit.lang,
        i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &url,
        here: &here,
        plural: &plural,
        columns: &choices,
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
    let limits = Limits {
        edit: base.list.edit,
        delete: base.list.delete,
        order: orders_rows(parent, &base.list),
        bulk: true,
        one: false,
    };
    let links = base.links;
    let table = child
        .related_list(request, base.query, base.left_out, limits, list_state, &cx)
        .await?;
    let mut table = serde_json::to_value(table)?;
    crate::table::list::place_row_actions(&mut table);
    // The pages its rows open, and what its rows send, name the list: what it takes away holds
    // there, and a handler there may take the list's record as its parent.
    let via = via_named(parent_slug, key, relation);
    let limits = RelationLimits {
        via: via.clone(),
        edit: !base.list.withheld.edit,
        delete: !base.list.withheld.delete,
    };
    if let Some(rows) = table["rows"].as_array_mut() {
        for row in rows {
            for link in ["view_url", "edit_url"] {
                if let Some(url) = row[link].as_str() {
                    row[link] = Value::from(with_via(url, Some(&limits)));
                }
            }
        }
    }
    // The related resource's own table downloads its records.
    table["export_url"] = Value::Null;
    let mut attach = Value::Null;
    if let Some(links) = links.as_ref().filter(|_| editable) {
        let shown = Linked {
            child: child.as_ref(),
            list: &base.list,
            links,
            here: &here,
            picked,
            parent_label: parent.info().label(i18n, &visit.lang),
        };
        attach = link_view(state, visit, request, shown, &mut table).await?;
    }
    let creates = editable
        && (base.fill.is_some() || (base.list.linked && base.list.create && links.is_some() && child.has_form()));
    let may_create = match creates {
        true => child.may_create(request).await?,
        false => refusal::no(),
    };
    let create = match refusal::is_plain(&may_create) {
        false => {
            let mut query = form_urlencoded::Serializer::new(String::new());
            query.append_pair("via", &via);
            query.append_pair("back", back);
            let address = format!("{url}/create?{}", query.finish());
            serde_json::json!({
                "label": info.create_label(i18n, &visit.lang),
                "attrs": opener(&address, child.place(false)),
                "url": address,
                "refused": why(state, &visit.lang, &may_create),
            })
        }
        true => Value::Null,
    };
    Ok(Some(serde_json::json!({
        "id": format!("nv-related-{relation}"),
        "heading": i18n.get(&visit.lang, &crate::resource::words(relation), &[]),
        "url": here,
        "table": table,
        "slug": info.slug,
        "columns_url": state.0.url(&format!("/columns/{}", info.slug)),
        "edit_in": child.place(true).as_str(),
        "view_in": view_place(state, child.as_ref()).as_str(),
        "push_url": if embedded { "false" } else { "true" },
        "back": back,
        "via": via,
        "create": create,
        "attach": attach,
    })))
}

/// The card of a record's one related record, as its template draws it: the values the
/// related resource's table shows (those the user keeps), the record's title, a link to its
/// page when the related resource's policy lets the user read it and one to its form when it
/// lets them change it. `None` when the user
/// doesn't see the related resource.
pub(super) async fn card_view<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    base: ListBase,
) -> laravel::Result<Option<Value>> {
    let Ok(Some(child)) = crate::resource::of_model(&state.0.resources, base.list.related) else {
        return Ok(None);
    };
    let info = child.info();
    if !visit.resources.contains(&info.slug) {
        return Ok(None);
    }
    let i18n = &state.0.i18n;
    let url = state.0.url(&format!("/{}", info.slug));
    let plural = info.plural(i18n, &visit.lang);
    let choices = Choices::parse(request.cookie(&columns::cookie_name(&info.slug)).as_deref());
    let cx = ViewContext {
        lang: &visit.lang,
        i18n,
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
    let limits = Limits {
        edit: base.list.edit,
        delete: false,
        order: false,
        bulk: false,
        one: true,
    };
    let first = ListState::default();
    let table = child
        .related_list(request, base.query, base.left_out, limits, &first, &cx)
        .await?;
    let relation = base.list.relation;
    let heading = i18n.get(&visit.lang, &crate::resource::words(relation), &[]);
    let Some(row) = table.rows.first() else {
        return Ok(Some(serde_json::json!({
            "id": format!("nv-card-{relation}"),
            "heading": heading,
            "record": null,
        })));
    };
    let values: Vec<Value> = table
        .columns
        .iter()
        .zip(&row.cells)
        .filter(|(column, _)| !column.hidden)
        .map(|(column, cell)| serde_json::json!({ "label": column.label, "cell": cell }))
        .collect();
    let edit = (row.editable || row.edit_refused.is_some()).then(|| {
        serde_json::json!({
            "url": row.edit_url,
            "attrs": opener(&row.edit_url, child.place(true)),
            "refused": row.edit_refused,
        })
    });
    let view = row.view_url.as_ref().map(|url| {
        serde_json::json!({
            "url": url,
            "attrs": opener(url, view_place(state, child.as_ref())),
        })
    });
    // Its first value leads where a row's click does: the table's `row_url`, else the record's
    // page, else its form.
    let own = row
        .url
        .as_ref()
        .map(|url| serde_json::json!({ "url": url, "attrs": { "hx-boost": "false" } }));
    let link = own
        .or_else(|| view.clone())
        .or_else(|| edit.clone().filter(|_| row.editable));
    Ok(Some(serde_json::json!({
        "id": format!("nv-card-{relation}"),
        "heading": heading,
        "record": {
            "title": row.title,
            "values": values,
            "view": view,
            "edit": edit,
            "link": link,
        },
    })))
}

/// A related list that attaches or detaches, as [`link_view`] draws what that adds.
struct Linked<'a> {
    /// The related resource.
    child: &'a dyn AnyResource,
    list: &'a crate::relation::ListSpec,
    links: &'a AttachBy,
    /// The list's own address, which its links' addresses are under.
    here: &'a str,
    /// The record picked to link without the script.
    picked: Option<&'a str>,
    /// What the list's record is, as the heading of the join row's columns.
    parent_label: String,
}

/// What a list that attaches and detaches adds to the related resource's table, `table`: "Detach"
/// on each row and for the selected rows, and a switch for each join row column it toggles. Returns
/// how it attaches records the user picks ("Attach"), when it does: those not attached yet, all of them
/// when few, else searched as the user types or on a page of their own.
async fn link_view<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    shown: Linked<'_>,
    table: &mut Value,
) -> laravel::Result<Value> {
    let Linked {
        child,
        list,
        links,
        here,
        picked,
        parent_label,
    } = shown;
    let i18n = &state.0.i18n;
    let lang = visit.lang.as_str();
    let text = |key: &str| i18n.get(lang, key, &[]);
    let rows = table["rows"].as_array().cloned().unwrap_or_default();
    if list.detach && !rows.is_empty() {
        let url = format!("{here}/detach");
        // A has-many's record changes itself, so who may change it detaches it.
        let refused = match links {
            AttachBy::Moves(_) => kept_here(request, child, &rows).await?,
            AttachBy::Links(_) => Default::default(),
        };
        // Whether a row shows "Detach", a refused one too, which says why; whether any may.
        let (mut shown, mut any) = (false, false);
        for row in table["rows"].as_array_mut().into_iter().flatten() {
            let refusal = row["key"].as_str().and_then(|key| refused.get(key));
            if refusal.is_some_and(refusal::is_plain) {
                continue;
            }
            any |= refusal.is_none();
            let allowed = refusal.is_none();
            let refused = refusal.and_then(|answer| why(state, lang, answer));
            let title = row["title"].as_str().unwrap_or_default().to_owned();
            let detach = serde_json::json!({
                "url": url,
                "label": text("Detach"),
                "icon": "unlink",
                "color": "gray",
                "confirm": i18n.get(lang, "Detach :title from this record?", &[("title", title)]),
                "explain": Value::Null,
                "asks": false,
                "leaves": false,
                "shown": Value::Null,
                "delete": false,
                "refused": refused,
            });
            if let Some(actions) = row["actions"].as_array_mut() {
                actions.push(detach);
            }
            shown = true;
            if allowed {
                row["selectable"] = Value::Bool(true);
            }
        }
        if let Some(bulk) = table["bulk_actions"].as_array_mut().filter(|_| any) {
            bulk.push(serde_json::json!({
                "url": url,
                "label": text("Detach"),
                "icon": "unlink",
                "color": "gray",
                "confirm": text("Detach the selected records from this record?"),
                "explain": Value::Null,
                "asks": false,
                "leaves": false,
                "shown": Value::Null,
                "delete": false,
                "refused": Value::Null,
            }));
        }
        if any {
            table["selectable"] = Value::Bool(true);
            table["boxes"] = Value::Bool(true);
        }
        if shown {
            table["has_actions"] = Value::Bool(true);
        }
        // With "Detach" on every row, a row with an action of its own has two: they are placed
        // again.
        crate::table::list::place_row_actions(table);
    }
    let joins = match links {
        AttachBy::Links(links) => links.joins.as_ref(),
        AttachBy::Moves(_) => None,
    };
    if let (false, Some(joins)) = (list.toggles.is_empty(), joins) {
        let keys: Vec<String> = rows
            .iter()
            .filter_map(|row| row["key"].as_str().map(str::to_owned))
            .collect();
        let values = if keys.is_empty() {
            Default::default()
        } else {
            joins(keys).await?
        };
        // Under a heading of their own: the record's, not the related record's columns.
        let names: Vec<String> = list
            .toggles
            .iter()
            .map(|toggle| format!("join_{}", toggle.column))
            .collect();
        let group = serde_json::json!({
            "key": "join",
            "heading": parent_label,
            "members": names.join(" "),
            "span": names.len(),
            "empty": false,
        });
        match table["groups"].as_array_mut() {
            Some(groups) => groups.push(group),
            None => {
                let span = table["columns"].as_array().map_or(0, Vec::len);
                let before =
                    serde_json::json!({ "key": "", "heading": null, "members": "", "span": span, "empty": true });
                table["groups"] = Value::Array(if span > 0 { vec![before, group] } else { vec![group] });
            }
        }
        for toggle in &list.toggles {
            let label = i18n.get(
                lang,
                ":column here",
                &[("column", i18n.get(lang, &crate::resource::words(toggle.column), &[]))],
            );
            let name = format!("join_{}", toggle.column);
            if let Some(columns) = table["columns"].as_array_mut() {
                columns.push(serde_json::json!({
                    "name": name,
                    "label": label,
                    "align": "center",
                    "sort_url": null,
                    "sorted": null,
                    "hidden": false,
                    "visible_from": null,
                    "style": null,
                    "cell_style": null,
                    "shrink": true,
                    "wrap": false,
                    "heads": false,
                }));
            }
            for row in table["rows"].as_array_mut().into_iter().flatten() {
                let key = row["key"].as_str().unwrap_or_default().to_owned();
                let on = values
                    .get(&key)
                    .and_then(|join| join[toggle.column].as_bool())
                    .unwrap_or(false);
                let cell = serde_json::json!({
                    "name": name,
                    "field": toggle.column,
                    "align": "center",
                    "kind": "toggle",
                    "text": label,
                    "on": on,
                    "action": format!("{here}/link/{}", crate::table::list::encode_segment(&key)),
                    "color": null,
                    "icon": null,
                    "placeholder": false,
                    "copy": null,
                    "description": null,
                    "url": null,
                    "new_tab": false,
                    "tooltip": null,
                    "lead": null,
                });
                if let Some(cells) = row["cells"].as_array_mut() {
                    cells.push(cell);
                }
            }
        }
    }
    if !list.attach {
        return Ok(Value::Null);
    }
    let picker = form::Picker {
        related: form::PickedFrom::Model(list.related),
        narrowing: Some(links.narrowing(false).clone()),
        owner: None,
        title: None,
        creatable: false,
        editable: false,
        many: true,
    };
    let offering = child.offer(request, &picker, picked).await?;
    let remote = offering.all.is_none();
    let options: Vec<Value> = offering
        .all
        .unwrap_or_else(|| offering.current.into_iter().collect())
        .into_iter()
        .map(|record| serde_json::json!({ "value": record.key, "label": record.title }))
        .collect();
    if options.is_empty() && !remote {
        // Every record the user sees is linked already.
        return Ok(Value::Null);
    }
    let pick = format!("{here}/attach");
    let mut choose = form_urlencoded::Serializer::new(String::new());
    choose.append_pair("back", here);
    Ok(serde_json::json!({
        "url": pick,
        "label": text("Attach"),
        "placeholder": text("Find records to attach…"),
        "options": options,
        "picked": picked.map(|key| vec![key]).unwrap_or_default(),
        "remote": remote,
        "pick_url": pick,
        "choose": format!("{pick}?{}", choose.finish()),
        "chip_values": state.0.chip_values,
    }))
}

/// The records of a has-many's list, shown as `rows`, that the user may not change, and so not
/// detach: each by its key, with why.
async fn kept_here(
    request: &Request,
    child: &dyn AnyResource,
    rows: &[Value],
) -> laravel::Result<std::collections::HashMap<String, Answer>> {
    let keys: Vec<String> = rows
        .iter()
        .filter_map(|row| row["key"].as_str().map(str::to_owned))
        .collect();
    let picker = form::Picker {
        related: form::PickedFrom::Model(child.info().model),
        narrowing: None,
        owner: None,
        title: None,
        creatable: false,
        editable: false,
        many: true,
    };
    let mut kept = std::collections::HashMap::new();
    for record in child.picked_lines(request, &picker, &keys, false).await? {
        let answer = child.may_of_line(request, OfLine::Update(&record)).await?;
        if !answer.allowed() {
            kept.insert(child.line_key(&record), answer);
        }
    }
    Ok(kept)
}

/// What the list template reads of a related list, as its own names: the list's table, where
/// its links lead, its ids, and where its actions come back to.
fn list_data(list: &Value) -> Value {
    serde_json::json!({
        "related": list,
        "table": list["table"],
        "list_url": list["url"],
        "slug": list["slug"],
        "columns_url": list["columns_url"],
        "edit_in": list["edit_in"],
        "view_in": list["view_in"],
        "list_id": list["id"],
        "push_url": list["push_url"],
        "back_here": list["back"],
    })
}

/// Whose related lists a form's page shows, and which list's tab the address opens.
pub(super) struct Shown<'a> {
    pub(super) parent: &'a dyn AnyResource,
    pub(super) key: &'a str,
    pub(super) open: Option<&'a str>,
    /// The record's page they are drawn on: its form or its own page.
    pub(super) here: String,
    /// The user may change the record, so its lists may add records to it.
    pub(super) editable: bool,
}

/// Whether a record's page shows these many related lists of `parent` as tabs.
fn as_tabs(state: &State, parent: &dyn AnyResource, lists: usize) -> bool {
    lists > 1 && parent.related_layout().unwrap_or(state.0.related_layout) == RelatedLayout::Tabs
}

/// The related lists under a record's form, at their first page: one after another, or as
/// tabs, of which only the open one's list is drawn; the others are fetched when opened, or,
/// without the script, their tab's link opens the page again with that tab open. Empty when the
/// user sees none of them.
pub(super) async fn related_lists<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    shown: Shown<'_>,
    bases: Vec<ListBase>,
) -> laravel::Result<String> {
    let Shown {
        parent,
        key,
        open,
        here,
        editable,
    } = shown;
    let slug = &parent.info().slug;
    let first = ListState::default();
    let tabs = as_tabs(state, parent, bases.len());
    let seen = |base: &ListBase| {
        crate::resource::of_model(&state.0.resources, base.list.related)
            .ok()
            .flatten()
            .filter(|child| visit.resources.contains(&child.info().slug))
    };
    let bases: Vec<ListBase> = bases.into_iter().filter(|base| seen(base).is_some()).collect();
    if bases.is_empty() {
        return Ok(String::new());
    }
    let mut data = serde_json::json!({ "lang": visit.lang });
    if !tabs {
        let mut lists = Vec::new();
        for base in bases {
            let at = RelatedAt {
                parent,
                key,
                base,
                list_state: &first,
                embedded: true,
                back: &here,
                picked: None,
                editable,
            };
            if let Some(list) = related_view(state, visit, request, at).await? {
                lists.push(list_html(state, visit, &list)?);
            }
        }
        data["lists"] = Value::from(lists.join(""));
        return Ok(view("navis::resources._related-lists", data).render()?.into_string());
    }
    let opened = open
        .filter(|open| bases.iter().any(|base| base.list.relation == *open))
        .unwrap_or(bases[0].list.relation)
        .to_owned();
    let mut views = Vec::new();
    let mut active = String::new();
    for base in bases {
        let Some(child) = seen(&base) else { continue };
        let relation = base.list.relation;
        let url = format!("{here}?related={relation}");
        let is_open = relation == opened;
        let count = if is_open {
            // The tab over the list says how many records there are, whichever of them it opens on.
            let whole = match child.opens_narrowed() {
                true => Some(child.related_count(request, base.query.as_ref()).await?),
                false => None,
            };
            let at = RelatedAt {
                parent,
                key,
                base,
                list_state: &first,
                embedded: true,
                back: &url,
                picked: None,
                editable,
            };
            let Some(list) = related_view(state, visit, request, at).await? else {
                continue;
            };
            let mut data = list_data(&list);
            data["lang"] = Value::from(visit.lang.clone());
            data["first_day"] = Value::from(shell::first_day(&state.0, &visit.lang));
            data["time_zone"] = Value::from(shell::time_zone(&state.0));
            active = view("navis::resources._list", data).render()?.into_string();
            // An empty list draws no pages.
            whole.unwrap_or_else(|| list["table"]["pagination"]["total"].as_u64().unwrap_or_default())
        } else {
            child.related_count(request, base.query.as_ref()).await?
        };
        views.push(serde_json::json!({
            "id": format!("nv-related-{relation}"),
            "heading": state.0.i18n.get(&visit.lang, &crate::resource::words(relation), &[]),
            "icon": child.info().icon.svg("nv-icon"),
            "count": count,
            "url": url,
            "src": related_url(state, slug, key, relation),
            "active": is_open,
        }));
    }
    data["tabs"] = Value::from(views);
    data["active"] = Value::from(active);
    Ok(view("navis::resources._related-lists", data).render()?.into_string())
}

/// A related list's section under a record's form, drawn on its own: the list template reads
/// its table under the names a resource's table page gives it.
fn list_html<U>(state: &State, visit: &Visit<U>, list: &Value) -> laravel::Result<String> {
    let mut data = list_data(list);
    data["lang"] = Value::from(visit.lang.clone());
    data["first_day"] = Value::from(shell::first_day(&state.0, &visit.lang));
    data["time_zone"] = Value::from(shell::time_zone(&state.0));
    Ok(view("navis::resources._related", data).render()?.into_string())
}

/// `GET {panel}/related/{resource}/{key}/{relation}`: a related list of a record, on a page of
/// its own, at the state the address asks for; what the list under the record's form links to,
/// and what its links fetch with the script. For whoever may change the record and see the
/// related resource.
pub(crate) async fn related<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation)): Params<(String, String, String)>,
    Query(params): Query<ListParams>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (_, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let parent = resource_of(&state, &visit, &slug)?;
    let Some(crate::resource::ListsOf {
        lists,
        viewable,
        editable,
        ..
    }) = parent.lists_of(&request, &key, &state.0.resources).await?
    else {
        return Err(laravel::abort(404));
    };
    let shown = lists.iter().filter(|base| !base.list.card).count();
    let Some(base) = lists
        .into_iter()
        .find(|base| base.list.relation == relation && !base.list.card)
    else {
        return Err(laravel::abort(404));
    };
    // The record's page the list is under: the one that fetched it, else the record's own
    // page when the user may read it there, else its form.
    let edit = edit_url(&state, &slug, &key);
    let own = view_url(&state, &slug, &key).filter(|_| viewable);
    let current = request
        .header("hx-current-url")
        .map(local_part)
        .map(|current| current.split(['?', '#']).next().unwrap_or(current).to_owned());
    let fetched = request.header("hx-request") == Some("true");
    let page = match &current {
        Some(current) if fetched && (*current == edit || own.as_ref() == Some(current)) => current.clone(),
        _ => own.unwrap_or(edit),
    };
    // Fetched by the list under the record's page, which stays where it is.
    let embedded = fetched && current.as_ref() == Some(&page);
    // Under a page whose lists are tabs, what the list does comes back to its tab.
    let form = match as_tabs(&state, parent.as_ref(), shown) {
        true => format!("{page}?related={relation}"),
        false => page,
    };
    let here = related_url(&state, &slug, &key, &relation);
    let list_state = ListState::parse(&params, request.uri().query());
    let back = if embedded { form.clone() } else { list_state.url(&here) };
    let title = base.title.clone();
    // Without the script, the record picked on the page that picks one to link.
    let picked = form_urlencoded::parse(request.uri().query().unwrap_or_default().as_bytes())
        .find(|(name, _)| name == "_attach")
        .map(|(_, key)| key.into_owned());
    let at = RelatedAt {
        parent: parent.as_ref(),
        key: &key,
        base,
        list_state: &list_state,
        embedded,
        back: &back,
        picked: picked.as_deref(),
        editable,
    };
    let Some(list) = related_view(&state, &visit, &request, at).await? else {
        return Err(laravel::abort(403));
    };
    let info = parent.info();
    let heading = list["heading"].as_str().unwrap_or_default().to_owned();
    let current = format!("/{}", info.slug);
    let page = Page {
        title: heading.clone(),
        current: &current,
    };
    let mut data = shell::context(&state.0, &visit.visitor(), &page);
    data["subheading"] = Value::from(title.clone());
    data["breadcrumbs"] = serde_json::json!([
        { "label": info.plural(&state.0.i18n, &visit.lang), "url": state.0.url(&current) },
        { "label": title, "url": form },
        { "label": heading, "url": null },
    ]);
    data["back"] = serde_json::json!({ "label": title, "url": form });
    let pushed = list["table"]["here_url"].as_str().unwrap_or_default().to_owned();
    if let (Some(data), Value::Object(own)) = (data.as_object_mut(), list_data(&list)) {
        data.extend(own);
    }
    let response = view("navis::resources.related", data).into_response();
    if request.header("hx-request") == Some("true") && !embedded && !pushed.is_empty() && !fetches_options(&request) {
        return Ok(response.with_header("HX-Push-Url", pushed));
    }
    Ok(response)
}

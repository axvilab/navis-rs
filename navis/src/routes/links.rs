//! Linking records through a relation: the related list a record was opened from, its limits and
//! its parent, attach, detach and link.

use super::*;

use crate::parent::FoundParent;
use crate::resource::{AttachBy, ListsOf};

/// The parts of a `via` (`customers/5/orders`): the parent's resource, the parent's key, read
/// back from how an address writes it, and the relation.
fn via_parts(via: &str) -> Option<(&str, String, &str)> {
    let [slug, key, relation] = via.split('/').collect::<Vec<_>>()[..] else {
        return None;
    };
    let key = form_urlencoded::parse(format!("k={key}").as_bytes())
        .next()
        .map(|(_, key)| key.into_owned())
        .unwrap_or_default();
    Some((slug, key, relation))
}

/// The `via` that names the related list `relation` of the record with this key of the resource
/// at `slug`.
pub(super) fn via_named(slug: &str, key: &str, relation: &str) -> String {
    format!("{slug}/{}/{relation}", crate::table::list::encode_segment(key))
}

/// The related list `via` names, of `child`'s records, with its record read through the
/// parent's resource: its `fn query`, and its policy's `view` or `update`, as the record's own
/// page and form read it.
pub(super) struct ViaList<'a> {
    pub(super) parent: &'a Arc<dyn AnyResource>,
    key: String,
    pub(super) via: String,
    pub(super) base: ListBase,
    record: Arc<dyn std::any::Any + Send + Sync>,
    editable: bool,
}

/// The related list `via` names, for a request that takes something from it: a 404 when there is
/// no such record among those the user sees, or no such list of `child`'s records; a 403 when the
/// user doesn't see the parent's resource, or the policy lets them neither read the record nor
/// change it.
pub(super) async fn via_list<'a, U>(
    state: &'a State,
    visit: &Visit<U>,
    request: &Request,
    child: &dyn AnyResource,
    via: &str,
) -> laravel::Result<ViaList<'a>> {
    let Some((slug, key, relation)) = via_parts(via) else {
        return Err(laravel::abort(404));
    };
    let parent = resource_of(state, visit, slug)?;
    let Some(ListsOf {
        lists,
        editable,
        record,
        ..
    }) = parent.lists_of(request, &key, &state.0.resources).await?
    else {
        return Err(laravel::abort(404));
    };
    let found = lists
        .into_iter()
        .find(|base| base.list.relation == relation && base.list.related == child.info().model);
    let Some(base) = found else {
        return Err(laravel::abort(404));
    };
    Ok(ViaList {
        parent,
        via: via_named(slug, &key, relation),
        key,
        base,
        record,
        editable,
    })
}

impl ViaList<'_> {
    /// The list's record, as a handler takes it for its parent.
    fn found(&self) -> laravel::Result<FoundParent> {
        found_parent(self.parent, self.base.list.relation, Arc::clone(&self.record))
    }
}

/// `record`, of the resource `parent`, as a handler takes it for the parent of its list `relation`.
fn found_parent(
    parent: &Arc<dyn AnyResource>,
    relation: &str,
    record: Arc<dyn std::any::Any + Send + Sync>,
) -> laravel::Result<FoundParent> {
    let Some(relation) = parent.relations().iter().find(|known| known.name == relation) else {
        return Err(laravel::abort(404));
    };
    Ok(FoundParent {
        record,
        model_name: parent.info().model_name,
        relation: relation.method,
    })
}

/// The related list of another record a form creates a record from, as `via` names it
/// (`customers/5/orders`): what ties the new record to that record, and the list's records.
/// A 404 when there is no such list of `child`'s records, or it doesn't create them; a 403 when
/// the user may not change that record.
pub(super) async fn via_of<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    child: &dyn AnyResource,
    via: &str,
) -> laravel::Result<(ViaShown, Box<dyn std::any::Any + Send>)> {
    let listed = via_list(state, visit, request, child, via).await?;
    // A record joins another's list only where the user may change that one.
    if !listed.editable {
        return Err(laravel::abort(403));
    }
    let parent = listed.found()?;
    let back = edit_url(state, &listed.parent.info().slug, &listed.key);
    let listed_label = listed.parent.info().label(&state.0.i18n, &visit.lang);
    let ViaList {
        via,
        base:
            ListBase {
                list,
                title,
                query,
                fill,
                links,
                ..
            },
        ..
    } = listed;
    // A has-many's list fills the key that ties a new record to the record; a many-to-many's
    // links it.
    let (fill, attach) = match (fill, links) {
        (Some(fill), _) => (Some(fill), None),
        (None, Some(AttachBy::Links(links))) if list.linked && list.create && child.has_form() => {
            (None, Some(links.attach))
        }
        _ => return Err(laravel::abort(404)),
    };
    let shown = ViaShown {
        via,
        fill,
        title,
        kind: listed_label,
        back,
        attach,
        parent,
    };
    Ok((shown, query))
}

/// The parent of the related list `via` names, when `handler` of `child` takes it: read as the
/// parent's own page reads it, with every record of `keys`, the handler's own, in that list. A
/// `via` that leads nowhere is a 404 or a 403, never a parent quietly missing; no `via`, or a
/// handler that takes no parent, is none, and nothing is read.
pub(super) async fn parent_of<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    (child, handler): (&dyn AnyResource, Handler<'_>),
    (via, keys): (Option<&str>, &[String]),
) -> laravel::Result<Option<FoundParent>> {
    let Some(via) = via.filter(|_| child.takes(handler).parent) else {
        return Ok(None);
    };
    let listed = via_list(state, visit, request, child, via).await?;
    let found = listed.found()?;
    if !keys.is_empty() && !child.holds(request, listed.base.query, keys).await? {
        return Err(laravel::abort(404));
    }
    Ok(Some(found))
}

/// What a related list lets be done with its records, carried to the record's page, dialog and
/// form opened from it, and to what they send: `via` names the list (`customers/5/orders`).
#[derive(Clone)]
pub(super) struct RelationLimits {
    pub(super) via: String,
    pub(super) edit: bool,
    pub(super) delete: bool,
}

/// What the related list `via` names (`customers/5/orders`) lets be done with `child`'s records,
/// read from the list's definition alone: the limits only take away from the screens its rows
/// open, so they need no record, and a `via` that leads nowhere, stale or written by hand, means
/// no list and no limits, the resource's own table.
pub(super) fn relation_limits(state: &State, child: &dyn AnyResource, via: Option<&str>) -> Option<RelationLimits> {
    let (slug, key, relation) = via_parts(via?)?;
    let parent = state.0.resources.get(slug)?;
    let list = parent
        .lists()
        .iter()
        .find(|list| list.relation == relation && list.related == child.info().model)?;
    Some(RelationLimits {
        via: via_named(slug, &key, relation),
        edit: !list.withheld.edit,
        delete: !list.withheld.delete,
    })
}

/// The related list a request from a record's page, dialog or form names in `_via`, or, sent
/// from a related list's own row, its address in `back` (`/admin/related/customers/5/orders`).
pub(super) fn sent_via(state: &State, via: Option<&str>, back: Option<&str>) -> Option<String> {
    if let Some(via) = via {
        return Some(via.to_owned());
    }
    let rest = local_part(back?).strip_prefix(&state.0.url("/related/"))?;
    let path = rest.split(['?', '#']).next().unwrap_or(rest);
    Some(path.to_owned())
}

/// What a record's form sent again, such as after a field's action, names of the related list
/// the form was opened from.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct ViaSent {
    #[serde(default, rename = "_via")]
    via: Option<String>,
}

/// A record's form drawn again, as opened from the related list its `_via` names: without
/// Delete when that list takes deleting away, and naming the list again.
pub(super) async fn limit_form(
    state: &State,
    request: &Request,
    resource: &dyn AnyResource,
    data: &mut Value,
) -> laravel::Result<()> {
    let sent: ViaSent = request.validate().await?;
    let Some(limits) = relation_limits(state, resource, sent.via.as_deref()) else {
        return Ok(());
    };
    if !limits.delete
        && let Some(data) = data.as_object_mut()
    {
        data.remove("delete");
    }
    in_list(data, &limits.via);
    Ok(())
}

/// Names the related list `via` in a form's data: the form sends it, and the form's own page,
/// which a dialog names to the requests sent from it, opens in the same list.
pub(super) fn in_list(data: &mut Value, via: &str) {
    data["via"] = Value::from(via);
    if let Some(page) = data["page"].as_str() {
        data["page"] = Value::from(url_in_list(page, via));
    }
}

/// `url` with the related list `via` it was opened from.
fn url_in_list(url: &str, via: &str) -> String {
    let join = if url.contains('?') { '&' } else { '?' };
    format!("{url}{join}via={}", crate::table::list::encode(via))
}

/// `url` with the related list it was opened from.
pub(super) fn with_via(url: &str, limits: Option<&RelationLimits>) -> String {
    match limits {
        Some(limits) => url_in_list(url, &limits.via),
        None => url.to_owned(),
    }
}

/// The related list a form creates a record from, as the form shows it.
#[derive(Clone)]
pub(super) struct ViaShown {
    /// As the form sends it back.
    pub(super) via: String,
    /// What ties the new record to the list's record; none for a many-to-many's list.
    pub(super) fill: Option<crate::resource::Fill>,
    /// What the list's record is called, and what its resource calls one.
    title: String,
    kind: String,
    /// The list's record's form.
    pub(super) back: String,
    /// Links the new record to the list's record, for a many-to-many's list.
    pub(super) attach: Option<crate::resource::KeysDo<()>>,
    /// The list's record, for a handler that takes its parent.
    pub(super) parent: FoundParent,
}

impl ViaShown {
    /// The form's fields that tie the new record to the list's record, which the form shows
    /// and sends as they are: the record's title, after what it is for a morph-to.
    pub(super) fn lock(&self, sections: &mut [SectionView]) {
        let Some(fill) = &self.fill else {
            return;
        };
        for field in sections.iter_mut().flat_map(|section| section.fields.iter_mut()) {
            let Some((_, value)) = fill.values().find(|(name, _)| *name == field.name) else {
                continue;
            };
            // What a morph-to's record is and the record, said as one.
            let shown = match field.kind.take() {
                Some(_) => {
                    field.waits = None;
                    format!("{} · {}", self.kind, self.title)
                }
                None => self.title.clone(),
            };
            value.clone_into(&mut field.value);
            field.control = "picker";
            field.options = Vec::new();
            field.picker = Some(form::PickerView {
                url: String::new(),
                choose: String::new(),
                remote: false,
                read_only: Some(shown),
                create: None,
                edit: None,
            });
        }
    }
}

/// A related list that attaches or detaches records, and their resource.
pub(super) struct LinkedList<'a> {
    /// The resource of the record whose list it is.
    pub(super) parent: &'a Arc<dyn AnyResource>,
    pub(super) child: &'a Arc<dyn AnyResource>,
    list: crate::relation::ListSpec,
    /// What the list's record is called.
    pub(super) title: String,
    links: AttachBy,
    /// The list's record, for a handler that takes its parent.
    pub(super) found: FoundParent,
}

impl LinkedList<'_> {
    /// The records the list may detach (`linked`) or attach.
    pub(super) fn picker(&self, linked: bool) -> form::Picker {
        form::Picker {
            related: form::PickedFrom::Model(self.list.related),
            narrowing: Some(self.links.narrowing(linked).clone()),
            owner: None,
            title: None,
            creatable: false,
            editable: false,
            many: true,
        }
    }
}

/// The list `relation`, which attaches or detaches, of the record with this key of the resource
/// at `slug`, and its related resource, for whoever may change the record and sees the related resource: a 404
/// without the record or such a list, a 403 when the policy refuses or the user doesn't see the
/// related resource.
async fn linked_list<'a, U>(
    state: &'a State,
    visit: &Visit<U>,
    request: &Request,
    (slug, key, relation): (&str, &str, &str),
) -> laravel::Result<LinkedList<'a>> {
    let parent = resource_of(state, visit, slug)?;
    let Some(ListsOf {
        lists,
        editable,
        record,
        ..
    }) = parent.lists_of(request, key, &state.0.resources).await?
    else {
        return Err(laravel::abort(404));
    };
    // Links change only where the user may change the record.
    if !editable {
        return Err(laravel::abort(403));
    }
    let Some(base) = lists
        .into_iter()
        .find(|base| base.list.relation == relation && base.links.is_some())
    else {
        return Err(laravel::abort(404));
    };
    let Some(links) = base.links else {
        return Err(laravel::abort(404));
    };
    let Ok(Some(child)) = crate::resource::of_model(&state.0.resources, base.list.related) else {
        return Err(laravel::abort(404));
    };
    if !visit.resources.contains(&child.info().slug) {
        return Err(laravel::abort(403));
    }
    Ok(LinkedList {
        parent,
        child,
        found: found_parent(parent, relation, record)?,
        list: base.list,
        title: base.title,
        links,
    })
}

/// Where a change to a related list's links goes back to: the record's form or the list's own
/// page, as the form sent, or the record's own page, else the record's form.
fn back_to_list(state: &State, (slug, key, relation): (&str, &str, &str), back: Option<&str>) -> String {
    let form = edit_url(state, slug, key);
    let list = related_url(state, slug, key, relation);
    let page = view_url(state, slug, key);
    back.and_then(sent_back)
        .filter(|back| {
            let path = back.split(['?', '#']).next().unwrap_or(back);
            (path == form || path == list || page.as_deref() == Some(path)) && !back.contains("//")
        })
        .map_or(form, str::to_owned)
}

/// The related records a list's link changes name, and where to go back to.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct LinkSent {
    #[serde(default)]
    records: Vec<String>,
    #[serde(default)]
    back: Option<String>,
    /// The question about them that was answered: see [`moves`](super::moves).
    #[serde(default, rename = "_confirmed")]
    confirmed: Option<String>,
    /// As [`ActionSent`]'s: every record the list matches, and the list.
    #[serde(default, rename = "_all")]
    all: Option<String>,
    #[serde(default, rename = "_list")]
    list: Option<String>,
}

/// The related records named once each, at most as many as a bulk action takes.
fn named_once(mut keys: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    keys.retain(|key| !key.is_empty() && seen.insert(key.clone()));
    keys.truncate(1000);
    keys
}

/// `POST {panel}/related/{resource}/{key}/{relation}/attach`: links the records picked to the
/// record, all or none in one transaction. Every one must be a record the user sees and not
/// linked yet; otherwise nothing is linked and the list says so. A has-many's list saves each with
/// this record as its parent: see [`move_records`].
pub(crate) async fn attach<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation)): Params<(String, String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (_, mut request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let names = (slug.as_str(), key.as_str(), relation.as_str());
    let linked = linked_list(&state, &visit, &request, names).await?;
    if !linked.list.attach {
        return Err(laravel::abort(404));
    }
    let sent: LinkSent = request.validate().await?;
    let back = back_to_list(&state, names, sent.back.as_deref());
    let keys = named_once(sent.records);
    if keys.is_empty() {
        return Ok(Redirect::to(back).into_response());
    }
    let links = match &linked.links {
        AttachBy::Links(links) => links,
        AttachBy::Moves(moves) => {
            let asked = Asked {
                to: Move::Attach,
                keys,
                confirmed: sent.confirmed,
                back,
            };
            return move_records(&state, &visit, &mut request, (&linked, moves), asked).await;
        }
    };
    let (picker, child) = (linked.picker(false), linked.child);
    let text = |key: &str| state.0.i18n.get(&visit.lang, key, &[]);
    let attached = laravel::db::transaction(async |_| {
        if !child.offers_all(&request, &picker, &keys).await? {
            return Ok(false);
        }
        (links.attach)(keys.clone()).await?;
        Ok(true)
    })
    .await?;
    let notice = if attached {
        Notice::new(Color::Success, text("Attached"))
    } else {
        Notice::new(
            Color::Warning,
            text("Nothing was attached: choose among the records offered."),
        )
    };
    back_with(&state.0, &request, vec![notice], back).await
}

/// `POST {panel}/related/{resource}/{key}/{relation}/detach`: unlinks the selected records, or
/// every record the list matches, from the record, in one transaction: only records the user sees.
/// A has-many's list saves each without its parent.
pub(crate) async fn detach<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation)): Params<(String, String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (_, mut request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let names = (slug.as_str(), key.as_str(), relation.as_str());
    let linked = linked_list(&state, &visit, &request, names).await?;
    if !linked.list.detach {
        return Err(laravel::abort(404));
    }
    let sent: LinkSent = request.validate().await?;
    let back = back_to_list(&state, names, sent.back.as_deref());
    let text = |key: &str| state.0.i18n.get(&visit.lang, key, &[]);
    let keys = if sent.all.is_some() {
        let named = (Vec::new(), sent.all.as_deref(), sent.list.as_deref());
        let selected = selected(&state, &visit, &request, linked.child.as_ref(), named).await?;
        let all = selected.all.as_ref();
        if all.and_then(|all| all.via.as_deref()) != Some(via_named(&slug, &key, &relation).as_str()) {
            return Err(laravel::Error::new(StatusCode::UNPROCESSABLE_ENTITY, WrongList));
        }
        if selected.too_many {
            let notice = too_many(&state, &visit.lang, linked.child.as_ref());
            return back_with(&state.0, &request, vec![notice], back).await;
        }
        if let Some(all) = all.filter(|all| all.grown) {
            let mut notice = Notice::new(Color::Warning, text("Nothing was done"));
            notice.body = Some(more_match(&state, &visit.lang, all.count));
            return back_with(&state.0, &request, vec![notice], back).await;
        }
        selected.keys
    } else {
        named_once(sent.records)
    };
    if keys.is_empty() {
        return Ok(Redirect::to(back).into_response());
    }
    let links = match &linked.links {
        AttachBy::Links(links) => links,
        AttachBy::Moves(moves) => {
            let asked = Asked {
                to: Move::Detach,
                keys,
                confirmed: None,
                back,
            };
            return move_records(&state, &visit, &mut request, (&linked, moves), asked).await;
        }
    };
    let (picker, child) = (linked.picker(true), linked.child);
    let detached = laravel::db::transaction(async |_| {
        if !child.offers_all(&request, &picker, &keys).await? {
            return Ok(false);
        }
        (links.detach)(keys.clone()).await?;
        Ok(true)
    })
    .await?;
    let notice = if detached {
        Notice::new(Color::Success, text("Detached"))
    } else {
        Notice::new(
            Color::Warning,
            text("Nothing was detached: choose among the list's records."),
        )
    };
    back_with(&state.0, &request, vec![notice], back).await
}

/// `POST {panel}/related/{resource}/{key}/{relation}/link/{child}`: switches a column of the join
/// row that links the record `child` to the record, as the form sends it (`featured=1`), for a
/// column the list toggles and a record linked to it that the user sees.
pub(crate) async fn link<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation, related)): Params<(String, String, String, String)>,
    mut request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let names = (slug.as_str(), key.as_str(), relation.as_str());
    let linked = linked_list(&state, &visit, &request, names).await?;
    let AttachBy::Links(links) = &linked.links else {
        return Err(laravel::abort(404));
    };
    let input = sent_values(&mut request).await?;
    let Some((toggle, on)) = linked.list.toggles.iter().find_map(|toggle| {
        let sent = input.get(toggle.column)?;
        Some((toggle, matches!(sent.as_str(), Some("1" | "true" | "on"))))
    }) else {
        return Err(laravel::abort(422));
    };
    let back = back_to_list(&state, names, input.get("back").and_then(Value::as_str));
    let picker = linked.picker(true);
    let child = linked.child;
    let keys = vec![related.clone()];
    let changed = laravel::db::transaction(async |_| {
        if !child.offers_all(&request, &picker, &keys).await? {
            return Ok(false);
        }
        (links.update)(related.clone(), (toggle.write)(on)).await?;
        Ok(true)
    })
    .await?;
    if !changed {
        return Err(laravel::abort(404));
    }
    back_with(&state.0, &request, Vec::new(), back).await
}

/// What the page that picks records to link asks: words to search, a page.
#[laravel::query]
pub(crate) struct AttachQuery {
    search: Option<String>,
    page: Option<u64>,
}

/// `GET {panel}/related/{resource}/{key}/{relation}/attach`: a page of the records a list may
/// attach, those the user sees and not attached yet, searched by the
/// related resource's search. A script gets the `<option>`s; without it a page whose records
/// lead back to the list's own page with the record picked, ready to link.
pub(crate) async fn attach_pick<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation)): Params<(String, String, String)>,
    Query(query): Query<AttachQuery>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let names = (slug.as_str(), key.as_str(), relation.as_str());
    let linked = linked_list(&state, &visit, &request, names).await?;
    if !linked.list.attach {
        return Err(laravel::abort(404));
    }
    let picker = linked.picker(false);
    let list = related_url(&state, &slug, &key, &relation);
    let i18n = &state.0.i18n;
    let parent = resource_of(&state, &visit, &slug)?;
    let page = PickPage {
        waits_for: Vec::new(),
        search: query.search.as_deref(),
        page: query.page,
        slug: &slug,
        action: format!("{list}/attach"),
        key: None,
        row: None,
        back: Some(&list),
        with: Vec::new(),
        sent_as: "_attach".into(),
        create: None,
        heading: None,
        hint: i18n.get(&visit.lang, "Choose one to attach.", &[]),
        crumbs: vec![
            (
                parent.info().plural(i18n, &visit.lang),
                Some(state.0.url(&format!("/{slug}"))),
            ),
            (
                i18n.get(&visit.lang, &crate::resource::words(&relation), &[]),
                Some(list.clone()),
            ),
        ],
    };
    pick_answer(&state, &visit, &request, linked.child.as_ref(), &picker, page).await
}

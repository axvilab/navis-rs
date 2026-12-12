//! Linking records through a relation: the limits a related list passes on, attach, detach and
//! link.

use super::*;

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
    let [slug, key, relation] = via.split('/').collect::<Vec<_>>()[..] else {
        return Err(laravel::abort(404));
    };
    let key = form_urlencoded::parse(format!("k={key}").as_bytes())
        .next()
        .map(|(_, key)| key.into_owned())
        .unwrap_or_default();
    let parent = resource_of(state, visit, slug)?;
    let Some((lists, _, editable)) = parent.lists_of(request, &key, &state.0.resources).await? else {
        return Err(laravel::abort(404));
    };
    // A record joins another's list only where the user may change that one.
    if !editable {
        return Err(laravel::abort(403));
    }
    let found = lists
        .into_iter()
        .find(|base| base.list.relation == relation && base.list.related == child.info().model);
    let Some(ListBase {
        list,
        title,
        query,
        fill,
        links,
        ..
    }) = found
    else {
        return Err(laravel::abort(404));
    };
    // A has-many's list fills the key that ties a new record to the record; a many-to-many's
    // links it.
    let (foreign_key, value, attach) = match (fill, links) {
        (Some(fill), _) => (fill.foreign_key, fill.value, None),
        (None, Some(links)) if list.linked && list.create && child.has_form() => {
            ("", String::new(), Some(links.attach))
        }
        _ => return Err(laravel::abort(404)),
    };
    let shown = ViaShown {
        via: format!("{slug}/{}/{relation}", crate::table::list::encode_segment(&key)),
        foreign_key,
        value,
        title,
        back: edit_url(state, slug, &key),
        attach,
    };
    Ok((shown, query))
}

/// What a related list lets be done with its records, carried to the record's page, dialog and
/// form opened from it, and to what they send: `via` names the list (`customers/5/orders`).
#[derive(Clone)]
pub(super) struct RelationLimits {
    pub(super) via: String,
    pub(super) edit: bool,
    pub(super) delete: bool,
}

/// The limits of the related list `via` names (`customers/5/orders`), when it lists `child`'s
/// records and takes something away: `None` for no such list or one that takes nothing away.
pub(super) async fn relation_limits<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    child: &dyn AnyResource,
    via: Option<&str>,
) -> laravel::Result<Option<RelationLimits>> {
    let Some([slug, key, relation]) = via
        .map(|via| via.split('/').collect::<Vec<_>>())
        .and_then(|parts| <[&str; 3]>::try_from(parts).ok())
    else {
        return Ok(None);
    };
    let key = form_urlencoded::parse(format!("k={key}").as_bytes())
        .next()
        .map(|(_, key)| key.into_owned())
        .unwrap_or_default();
    let parent = resource_of(state, visit, slug)?;
    let Some((lists, _, _)) = parent.lists_of(request, &key, &state.0.resources).await? else {
        return Ok(None);
    };
    let found = lists
        .into_iter()
        .find(|base| base.list.relation == relation && base.list.related == child.info().model);
    Ok(found
        .filter(|base| base.list.withheld.edit || base.list.withheld.delete)
        .map(|base| RelationLimits {
            via: format!("{slug}/{}/{relation}", crate::table::list::encode_segment(&key)),
            edit: !base.list.withheld.edit,
            delete: !base.list.withheld.delete,
        }))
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
pub(super) async fn limit_form<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    resource: &dyn AnyResource,
    data: &mut Value,
) -> laravel::Result<()> {
    let sent: ViaSent = request.validate().await?;
    let Some(limits) = relation_limits(state, visit, request, resource, sent.via.as_deref()).await? else {
        return Ok(());
    };
    if !limits.delete
        && let Some(data) = data.as_object_mut()
    {
        data.remove("delete");
    }
    data["via"] = Value::from(limits.via);
    Ok(())
}

/// `url` with the related list it was opened from, when that list takes something away.
pub(super) fn with_via(url: &str, limits: Option<&RelationLimits>) -> String {
    match limits {
        Some(limits) => {
            let join = if url.contains('?') { '&' } else { '?' };
            format!("{url}{join}via={}", crate::table::list::encode(&limits.via))
        }
        None => url.to_owned(),
    }
}

/// The related list a form creates a record from, as the form shows it.
#[derive(Clone)]
pub(super) struct ViaShown {
    /// As the form sends it back.
    pub(super) via: String,
    /// The new record's column that ties it to the list's record, and its value; none for a
    /// many-to-many's list.
    pub(super) foreign_key: &'static str,
    pub(super) value: String,
    /// What the list's record is called.
    title: String,
    /// The list's record's form.
    pub(super) back: String,
    /// Links the new record to the list's record, for a many-to-many's list.
    pub(super) attach: Option<crate::resource::KeysDo<()>>,
}

impl ViaShown {
    /// The form's field that ties the new record to the list's record, which the form shows
    /// and sends as it is: the record's title.
    pub(super) fn lock(&self, sections: &mut [SectionView]) {
        let field = sections
            .iter_mut()
            .flat_map(|section| section.fields.iter_mut())
            .find(|field| field.name == self.foreign_key);
        if let Some(field) = field {
            field.value.clone_from(&self.value);
            field.control = "picker";
            field.options = Vec::new();
            field.picker = Some(form::PickerView {
                url: String::new(),
                choose: String::new(),
                remote: false,
                read_only: Some(self.title.clone()),
                create: None,
                edit: None,
            });
        }
    }
}

/// A many-to-many's related list of the record with this key of the resource at `slug`, and its
/// related resource, for whoever may change the record and sees the related resource: a 404
/// without the record or such a list, a 403 when the policy refuses or the user doesn't see the
/// related resource.
async fn linked_list<'a, U>(
    state: &'a State,
    visit: &Visit<U>,
    request: &Request,
    (slug, key, relation): (&str, &str, &str),
) -> laravel::Result<(ListBase, crate::resource::LinkOps, &'a Arc<dyn AnyResource>)> {
    let parent = resource_of(state, visit, slug)?;
    let Some((lists, _, editable)) = parent.lists_of(request, key, &state.0.resources).await? else {
        return Err(laravel::abort(404));
    };
    // Links change only where the user may change the record.
    if !editable {
        return Err(laravel::abort(403));
    }
    let Some(mut base) = lists
        .into_iter()
        .find(|base| base.list.relation == relation && base.list.linked)
    else {
        return Err(laravel::abort(404));
    };
    let Some(links) = base.links.take() else {
        return Err(laravel::abort(404));
    };
    let Ok(Some(child)) = crate::resource::of_model(&state.0.resources, base.list.related) else {
        return Err(laravel::abort(404));
    };
    if !visit.resources.contains(&child.info().slug) {
        return Err(laravel::abort(403));
    }
    Ok((base, links, child))
}

/// Where a change to a related list's links goes back to: the record's form or the list's own
/// page, as the form sent, else the record's form.
fn back_to_list(state: &State, (slug, key, relation): (&str, &str, &str), back: Option<&str>) -> String {
    let form = edit_url(state, slug, key);
    let list = related_url(state, slug, key, relation);
    back.map(local_part)
        .filter(|back| {
            let path = back.split(['?', '#']).next().unwrap_or(back);
            (path == form || path == list) && !back.contains("//")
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
/// linked yet; otherwise nothing is linked and the list says so.
pub(crate) async fn attach<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation)): Params<(String, String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let names = (slug.as_str(), key.as_str(), relation.as_str());
    let (base, links, child) = linked_list(&state, &visit, &request, names).await?;
    if !base.list.attach {
        return Err(laravel::abort(404));
    }
    let sent: LinkSent = request.validate().await?;
    let back = back_to_list(&state, names, sent.back.as_deref());
    let keys = named_once(sent.records);
    if keys.is_empty() {
        return Ok(Redirect::to(back).into_response());
    }
    let picker = link_picker(&base, &links, false);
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
    back_with(&state.0, &request, vec![notice], back)
}

/// `POST {panel}/related/{resource}/{key}/{relation}/detach`: unlinks the selected records from
/// the record, in one transaction: only records the user sees.
pub(crate) async fn detach<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Params((slug, key, relation)): Params<(String, String, String)>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let names = (slug.as_str(), key.as_str(), relation.as_str());
    let (base, links, child) = linked_list(&state, &visit, &request, names).await?;
    if !base.list.detach {
        return Err(laravel::abort(404));
    }
    let sent: LinkSent = request.validate().await?;
    let back = back_to_list(&state, names, sent.back.as_deref());
    let keys = named_once(sent.records);
    if keys.is_empty() {
        return Ok(Redirect::to(back).into_response());
    }
    let picker = link_picker(&base, &links, true);
    let text = |key: &str| state.0.i18n.get(&visit.lang, key, &[]);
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
    back_with(&state.0, &request, vec![notice], back)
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
    let (base, links, child) = linked_list(&state, &visit, &request, names).await?;
    let input = sent_values(&mut request).await?;
    let Some((toggle, on)) = base.list.toggles.iter().find_map(|toggle| {
        let sent = input.get(toggle.column)?;
        Some((toggle, matches!(sent.as_str(), Some("1" | "true" | "on"))))
    }) else {
        return Err(laravel::abort(422));
    };
    let back = back_to_list(&state, names, input.get("back").and_then(Value::as_str));
    let picker = link_picker(&base, &links, true);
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
    back_with(&state.0, &request, Vec::new(), back)
}

/// What the page that picks records to link asks: words to search, a page.
#[laravel::query]
pub(crate) struct AttachQuery {
    search: Option<String>,
    page: Option<u64>,
}

/// `GET {panel}/related/{resource}/{key}/{relation}/attach`: a page of the records a
/// many-to-many's list may link, those the user sees and not linked yet, searched by the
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
    let (base, links, child) = linked_list(&state, &visit, &request, names).await?;
    if !base.list.attach {
        return Err(laravel::abort(404));
    }
    let picker = link_picker(&base, &links, false);
    let list = related_url(&state, &slug, &key, &relation);
    let i18n = &state.0.i18n;
    let parent = resource_of(&state, &visit, &slug)?;
    let page = PickPage {
        search: query.search.as_deref(),
        page: query.page,
        slug: &slug,
        action: format!("{list}/attach"),
        key: None,
        back: Some(&list),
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
    pick_answer(&state, &visit, &request, child.as_ref(), &picker, page).await
}

/// The records a many-to-many's list may change the links of: those linked to its record, or
/// those not linked yet.
fn link_picker(base: &ListBase, links: &crate::resource::LinkOps, linked: bool) -> form::Picker {
    form::Picker {
        related: base.list.related,
        narrowing: Some(if linked {
            links.linked.clone()
        } else {
            links.unlinked.clone()
        }),
        owner: None,
        title: None,
        creatable: false,
        editable: false,
        many: true,
    }
}

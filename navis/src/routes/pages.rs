//! The dashboard, the application's own pages and pages of a record, and the component gallery.

use laravel::http::Next;

use super::*;

/// The query parameter that asks a page for one of its live blocks alone, by the block's name.
pub(super) const PART: &str = "_part";

/// The query parameter that asks a page for its lazy blocks drawn with it, `_parts=all`.
const PARTS: &str = "_parts";

/// [`enter`] for an address that may be a page of blocks: quietly when the page asks it for one
/// of its live blocks.
pub(super) async fn enter_page<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    request: &Request,
) -> laravel::Result<Result<Visit<U>, Response>> {
    match query_param(request, PART) {
        Some(_) => enter_quietly(auth, state, request).await,
        None => enter(auth, state, request).await,
    }
}

/// The query of the page `request` asks for, its filters among it, without what asks for its live
/// blocks.
fn page_query(request: &Request) -> Vec<(String, String)> {
    form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .into_owned()
        .filter(|(name, _)| name != PART && name != PARTS)
        .collect()
}

/// The page `request` asks for, at its own address with its [`page_query`].
pub(super) fn page_address(request: &Request) -> String {
    let query = form_urlencoded::Serializer::new(String::new())
        .extend_pairs(page_query(request))
        .finish();
    match query.as_str() {
        "" => request.path().to_owned(),
        query => format!("{}?{query}", request.path()),
    }
}

/// Where the live blocks of the page `request` asks for are fetched from: the page's own
/// address, with its filters.
fn fetching(request: &Request) -> crate::block::Fetching {
    let page = page_address(request);
    let more = if page.contains('?') { '&' } else { '?' };
    let page = format!("{page}{more}");
    crate::block::Fetching {
        part: format!("{page}{PART}="),
        everything: format!("{page}{PARTS}=all"),
        draws_everything: query_param(request, PARTS).as_deref() == Some("all"),
    }
}

/// What the live blocks of a page take their arguments from: the page's parts and context, and
/// the record of a record's page, read again for each block that takes it.
struct PageParts<'a> {
    parts: Parts,
    context: crate::page::ErasedPage,
    of: Option<(&'a dyn AnyResource, &'a str)>,
    page: &'a crate::page::PageRegistration,
    request: &'a Request,
}

impl crate::block::LiveParts for PageParts<'_> {
    async fn parts(&self, takes_record: bool) -> laravel::Result<Parts> {
        let mut context = self.context.clone();
        if takes_record && let Some((resource, key)) = self.of {
            let Some((record, _)) = resource.record_for_page(self.request, key).await? else {
                return Err(laravel::abort(404));
            };
            context = context.about(self.page.record_of(resource, record));
        }
        let mut parts = self.parts.clone();
        parts.extensions.insert(context);
        Ok(parts)
    }
}

/// What a page of blocks is about: the record of a record's page, with its resource and key, and
/// the breadcrumbs above the page's own name.
#[derive(Default)]
pub(super) struct About<'a> {
    record: Option<crate::resource::Record>,
    of: Option<(&'a dyn AnyResource, &'a str)>,
    crumbs: Value,
    /// The address of a page that may hold a table of rows, which the table's state is part of:
    /// a page of the application's own, of a resource or of a record.
    rows_at: Option<String>,
}

/// The resource's own blocks on screen `which` drawn into the page's places: its header, above,
/// below and beside its content. Nothing when it has none, or the screen is in a dialog.
pub(super) async fn place_blocks<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    (which, record): (crate::screen::Which, Option<&crate::resource::Record>),
    request: &Request,
    data: &mut Value,
) -> laravel::Result<()> {
    let placed = resource.screen(which, record, request).await?;
    settle_sent(state, request).await?;
    let Some(mut placed) = placed else {
        return Ok(());
    };
    for blocks in [
        &mut placed.header,
        &mut placed.above,
        &mut placed.below,
        &mut placed.aside,
    ] {
        draw_shortcuts(state, visit, request, blocks).await?;
    }
    let mut ids = crate::block::ListIds::default();
    for blocks in [&mut placed.above, &mut placed.below, &mut placed.aside] {
        draw_record_lists(state, visit, request, blocks, (&mut ids, "")).await?;
    }
    let names = crate::i18n::Names {
        i18n: &state.0.i18n,
        lang: &visit.lang,
    };
    let html = async |blocks: &[crate::block::Block]| -> laravel::Result<String> {
        if blocks.is_empty() {
            return Ok(String::new());
        }
        let nodes = settled(state, &names, request, blocks).await?;
        Ok(view("navis::partials.blocks", serde_json::json!({ "nodes": nodes }))
            .render()?
            .into_string())
    };
    data["screen"] = serde_json::json!({
        "above": html(&placed.above).await?,
        "below": html(&placed.below).await?,
        "aside": html(&placed.aside).await?,
        "aside_width": placed.aside_width,
    });
    if !placed.header.is_empty() {
        data["page_actions"] = Value::from(html(&placed.header).await?);
    }
    Ok(())
}

/// `blocks` as their template reads them: the buttons as the user may press them, the captions in
/// the reader's language.
async fn settled(
    state: &State,
    names: &crate::i18n::Names<'_>,
    request: &Request,
    blocks: &[crate::block::Block],
) -> laravel::Result<Value> {
    let mut nodes = serde_json::to_value(blocks)?;
    refusal::settle_buttons(&state.0, request, &mut nodes).await?;
    crate::block::translate_captions(&mut nodes, names);
    Ok(nodes)
}

/// `GET {panel}/{page}`, and `GET {panel}/{page}/{key}` for a page with a key in its address:
/// one of the application's own pages, built of blocks.
pub(super) async fn own_page<U: PanelUser>(
    state: &State,
    visit: Visit<U>,
    (slug, key): (&str, Option<&str>),
    page: &crate::page::PageRegistration,
    (parts, request): (Parts, &Request),
) -> laravel::Result<Response> {
    let here = own_address(slug, page, key)?;
    if !visit.pages.iter().any(|seen| seen == slug) {
        return Err(laravel::abort(403));
    }
    page_of_blocks(
        state,
        visit,
        &format!("/{slug}"),
        page,
        About {
            rows_at: Some(here),
            ..About::default()
        },
        serde_json::json!({}),
        (parts, request),
    )
    .await
}

/// The address of the application's own page `slug`, with its `key` when its address ends in one:
/// a 404 when the page takes a key and none is given, or the other way round.
pub(super) fn own_address(
    slug: &str,
    page: &crate::page::PageRegistration,
    key: Option<&str>,
) -> laravel::Result<String> {
    match key {
        Some(key) if page.keyed => Ok(format!("/{slug}/{}", crate::table::list::encode_segment(key))),
        None if !page.keyed => Ok(format!("/{slug}")),
        _ => Err(laravel::abort(404)),
    }
}

/// `GET {panel}/{resource}/{page}` and `GET {panel}/{resource}/{key}/{page}`: a page the
/// application wrote for a resource, or for one of its records, under the resource's breadcrumbs.
pub(super) async fn resource_page<U: PanelUser>(
    state: &State,
    visit: Visit<U>,
    resource: &dyn AnyResource,
    page: &crate::page::PageRegistration,
    key: Option<&str>,
    (parts, request): (Parts, &Request),
) -> laravel::Result<Response> {
    let info = resource.info();
    let table = state.0.url(&format!("/{}", info.slug));
    let mut crumbs = vec![serde_json::json!({ "label": info.plural(&state.0.i18n, &visit.lang), "url": table })];
    let mut title = String::new();
    let record = match key {
        Some(key) => {
            let Some((record, record_title)) = resource.record_for_page(request, key).await? else {
                return Err(laravel::abort(404));
            };
            title = record_title;
            let url = resource.view_place().map(|_| {
                state
                    .0
                    .url(&format!("/{}/{}", info.slug, crate::table::list::encode_segment(key)))
            });
            crumbs.push(serde_json::json!({ "label": &title, "url": url }));
            Some(record)
        }
        None => None,
    };
    let context = crate::page::ErasedPage::current(request)?;
    if !page.lets_into(&context, resource, record.as_ref()) {
        return Err(laravel::abort(403));
    }
    let current = format!("/{}", info.slug);
    // The page's own address, which a table of rows on it keeps its state in.
    let here = match key {
        Some(key) => format!("{current}/{}/{}", crate::table::list::encode_segment(key), page.slug),
        None => format!("{current}/{}", page.slug),
    };
    let mut head = serde_json::json!({});
    // One block alone has no header around it.
    let whole = query_param(request, PART).is_none();
    if let (true, Some(key), Some(record)) = (whole, key, &record) {
        // The record's header, as on its own page, with the page's own actions after it.
        let (back, listed) = opened_from(state, resource, key, query_param(request, "back").as_deref(), request);
        let here = if listed {
            format!("{}?back={}", state.0.url(&here), crate::table::list::encode(&back))
        } else {
            state.0.url(&here)
        };
        // Opened from a related list that takes editing or deleting away, the page doesn't offer
        // them, as the record's own page doesn't.
        let limits = relation_limits(state, resource, query_param(request, "via").as_deref());
        let here = with_via(&here, limits.as_ref());
        let (editable, deletable) = resource.record_rights(request, record).await?;
        let header = HeaderOf {
            key,
            title: &title,
            record,
            rights: (&editable, &deletable),
            limits: limits.as_ref(),
        };
        record_header(
            state,
            &visit,
            request,
            resource,
            header,
            false,
            (&back, &here),
            &mut head,
        )
        .await?;
        if listed {
            let page_of = |other: &str| {
                Some(state.0.url(&format!(
                    "/{}/{}/{}",
                    info.slug,
                    crate::table::list::encode_segment(other),
                    page.slug
                )))
            };
            let walk = Walk {
                key,
                back: &back,
                open_in: Place::Page,
                page_of: &page_of,
            };
            head["neighbours"] = neighbours(state, &visit, request, resource, walk).await?;
        }
        head["back_url"] = Value::from(back.clone());
        head["record_tabs"] = record_tabs(
            state,
            &visit,
            resource,
            (key, record),
            request,
            (page.slug, listed.then_some(back.as_str()), limits.as_ref()),
        )
        .await?;
    }
    page_of_blocks(
        state,
        visit,
        &current,
        page,
        About {
            record: record.map(|record| page.record_of(resource, record)),
            of: key.map(|key| (resource, key)),
            crumbs: Value::Array(crumbs),
            rows_at: Some(here),
        },
        head,
        (parts, request),
    )
    .await
}

/// A page of blocks the application wrote, in the panel's layout: `current` is the address the
/// menu marks, `about` the record it is about and the breadcrumbs above its own name, `head` what
/// the page of a record shows of it besides: its header and its tabs.
pub(super) async fn page_of_blocks<U: PanelUser>(
    state: &State,
    visit: Visit<U>,
    current: &str,
    page: &crate::page::PageRegistration,
    about: About<'_>,
    head: Value,
    (mut parts, request): (Parts, &Request),
) -> laravel::Result<Response> {
    let About {
        record,
        of,
        crumbs,
        rows_at,
    } = about;
    let lang = visit.lang.clone();
    let mut context = crate::page::ErasedPage::current(request)?;
    let live = PageParts {
        parts: parts.clone(),
        context: context.clone(),
        of,
        page,
        request,
    };
    if let Some(record) = record {
        context = context.about(record);
    }
    parts.extensions.insert(context);
    let mut built = (page.render)(parts).await?;
    let names = crate::i18n::Names {
        i18n: &state.0.i18n,
        lang: &lang,
    };
    if let Some(name) = query_param(request, PART) {
        let Some(part) = crate::block::Block::draw_part(&mut built.blocks, &name, &live).await else {
            return Err(laravel::abort(404));
        };
        let mut part = vec![part];
        draw_shortcuts(state, &visit, request, &mut part).await?;
        let mut ids = crate::block::ListIds::default();
        draw_record_lists(state, &visit, request, &mut part, (&mut ids, &name)).await?;
        let nodes = settled(state, &names, request, &part).await?;
        return Ok(view("navis::partials.blocks", serde_json::json!({ "nodes": nodes })).into_response());
    }
    // The table of rows is drawn first: where its user left it elsewhere, the page goes there.
    let (mut rows, mut pushed) = (serde_json::Map::new(), None);
    if let Some(rows_at) = rows_at {
        match draw_rows(state, &visit, request, &mut built.blocks, &state.0.url(&rows_at)).await? {
            RowsDrawn::Nothing => {}
            RowsDrawn::Shown(drawn, here) => (rows, pushed) = (drawn, Some(here)),
            RowsDrawn::Reopened(response) => return Ok(response),
        }
    }
    let label = names.text(page.label);
    let mut data = shell::context(&state.0, &visit.visitor(), &Page { title: label, current });
    for (name, value) in rows {
        data[name] = value;
    }
    data["has_live"] =
        Value::from(crate::block::Block::draw_live(&mut built.blocks, &live, Some(&fetching(request))).await);
    // The header's are drawn with the page.
    crate::block::Block::draw_live(&mut built.actions, &live, None).await;
    draw_shortcuts(state, &visit, request, &mut built.blocks).await?;
    let mut ids = crate::block::ListIds::default();
    draw_record_lists(state, &visit, request, &mut built.blocks, (&mut ids, "")).await?;
    // On a page with filters its other forms keep them: the page is built with them again for what
    // a form sends, and shown with them after it.
    let filtered = crate::block::Block::place_filters(&mut built.blocks, request.path(), &page_query(request));
    let action = if filtered {
        page_address(request)
    } else {
        here_in_list(request)
    };
    // What was wrong with what a form of the page sent, and which form sent it: each form shows
    // its own.
    let session = request.session()?;
    let flashed = crate::block::Flashed {
        errors: session.get::<Value>("errors"),
        sent: session.old::<String>("_form"),
    };
    let labels = crate::block::Block::draw_forms(
        &mut built.blocks,
        &action,
        &names,
        &state.0.timezone,
        state.0.form_columns.count(),
        &flashed,
    );
    // What was wrong with what the page's form sent, said of each field by its label, in the
    // reader's language, in place of the framework's English the session flashed.
    if !labels.is_empty()
        && let Some(flashed) = flashed.errors
    {
        let forms = crate::i18n::relabel_flashed(flashed, &labels, &state.0.i18n, &lang);
        data["errors"] = forms.get("default").cloned().unwrap_or_else(|| serde_json::json!({}));
        data["form_errors"] = forms;
    }
    // The page's captions, as the developer wrote them in English, in the reader's language.
    let title = names.text(&built.title);
    data["title"] = Value::from(title.clone());
    data["heading"] = Value::from(title.clone());
    if let Value::Object(head) = head {
        for (name, value) in head {
            data[name] = value;
        }
    }
    if let Value::Array(mut crumbs) = crumbs {
        let back = crumbs.last().cloned().unwrap_or(Value::Null);
        crumbs.push(serde_json::json!({ "label": title, "url": null }));
        data["breadcrumbs"] = Value::Array(crumbs);
        data["back"] = back;
    }
    data["subheading"] = built
        .description
        .as_deref()
        .map_or(Value::Null, |description| Value::from(names.text(description)));
    data["blocks"] = settled(state, &names, request, &built.blocks).await?;
    data["warn_unsaved"] = Value::from(state.0.warn_unsaved);
    data["precognitive"] = Value::from(state.0.precognitive);
    if !built.actions.is_empty() {
        let actions = settled(state, &names, request, &built.actions).await?;
        let actions = view("navis::partials.blocks", serde_json::json!({ "nodes": actions }))
            .render()?
            .into_string();
        data["page_actions"] = Value::from(actions);
    }
    if let Some(width) = built.width {
        data["content_width"] = width
            .css(["64rem", "72rem", "80rem", "100%"])
            .map_or(Value::Null, Value::from);
    }
    settle_sent(state, request).await?;
    let response = view("navis::own-page", data).into_response();
    // The address of what the table of rows shows, as its list's page tells it.
    if let Some(here) = pushed.filter(|here| !here.is_empty())
        && request.header("hx-request") == Some("true")
        && !fetches_options(request)
    {
        return Ok(response.with_header("HX-Push-Url", here));
    }
    Ok(response)
}

/// The tabs of a record whose resource has pages of a record the application wrote: its own
/// page, as "Overview", and those pages the user may open, `current` marked; `null` without such
/// pages. Its form is the header's Edit button, not a tab. Opened from the table, `back`, each
/// tab still leads back to it and walks it; opened from a related list, `limits`, each keeps
/// what that list takes away.
pub(super) async fn record_tabs<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    (key, record): (&str, &crate::resource::Record),
    request: &Request,
    (current, back, limits): (&str, Option<&str>, Option<&RelationLimits>),
) -> laravel::Result<Value> {
    let info = resource.info();
    let pages: Vec<_> = state
        .0
        .resource_pages
        .iter()
        .filter(|((owner, _), page)| *owner == info.slug && page.record.is_some())
        .map(|(_, page)| *page)
        .collect();
    if pages.is_empty() {
        return Ok(Value::Null);
    }
    let base = format!("/{}/{}", info.slug, crate::table::list::encode_segment(key));
    let text = |text: &str| state.0.i18n.get(&visit.lang, text, &[]);
    let address = |path: String| {
        let url = match back {
            Some(back) => format!("{}?back={}", state.0.url(&path), crate::table::list::encode(back)),
            None => state.0.url(&path),
        };
        with_via(&url, limits)
    };
    let tab = |label: String, path: String, name: &str| serde_json::json!({ "label": label, "url": address(path), "active": name == current });
    let mut tabs = Vec::new();
    // Editing is the header's button, not a part of the record.
    if resource.view_place().is_some() {
        tabs.push(tab(text("Overview"), base.clone(), "view"));
    }
    let context = crate::page::ErasedPage::current(request)?;
    for page in pages {
        if page.lets_into(&context, resource, Some(record)) {
            tabs.push(tab(text(page.label), format!("{base}/{}", page.slug), page.slug));
        }
    }
    Ok(Value::Array(tabs))
}

/// `GET {panel}/{resource}/{key}/{page}`: a page the application wrote for one record.
pub(crate) async fn record_page<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, key, name)): Address<(String, String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let visit = match enter_page(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let Some(page) = state
        .0
        .resource_pages
        .get(&(slug.clone(), name))
        .filter(|page| page.record.is_some())
    else {
        return Err(laravel::abort(404));
    };
    resource_page(&state, visit, resource.as_ref(), page, Some(&key), (parts, &request)).await
}

/// `GET {panel}/{resource}/{page}/export` and `GET {panel}/{page}/{key}/export`: the table of rows
/// on a page of a resource, or on a page with a key in its address, as CSV, for whoever may open
/// the page, when the table offers that.
pub(crate) async fn page_export<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, key)): Address<(String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    if let Some(page) = state.0.pages.get(&slug) {
        return export_rows(&state, &visit, (&slug, Some(&key), page), (parts, &request)).await;
    }
    let resource = resource_of(&state, &visit, &slug)?;
    let Some(page) = state
        .0
        .resource_pages
        .get(&(slug.clone(), key))
        .filter(|page| page.record.is_none())
    else {
        return Err(laravel::abort(404));
    };
    export_resource_page_rows(&state, &visit, resource.as_ref(), (page, None), (parts, &request)).await
}

/// `GET {panel}/{resource}/{key}/{page}/export`: the table of rows on a page of one record, as
/// CSV, for whoever may open the page, when the table offers that.
pub(crate) async fn record_page_export<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, key, name)): Address<(String, String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(&state, &visit, &slug)?;
    let Some(page) = state
        .0
        .resource_pages
        .get(&(slug.clone(), name))
        .filter(|page| page.record.is_some())
    else {
        return Err(laravel::abort(404));
    };
    export_resource_page_rows(&state, &visit, resource.as_ref(), (page, Some(&key)), (parts, &request)).await
}

/// The table of rows on a page of `resource`, or of its record `key`, as CSV: the page is opened
/// as [`resource_page`] opens it, for the same users.
async fn export_resource_page_rows<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    (page, key): (&crate::page::PageRegistration, Option<&str>),
    (parts, request): (Parts, &Request),
) -> laravel::Result<Response> {
    let record = match key {
        Some(key) => {
            let Some((record, _)) = resource.record_for_page(request, key).await? else {
                return Err(laravel::abort(404));
            };
            Some(record)
        }
        None => None,
    };
    let mut context = crate::page::ErasedPage::current(request)?;
    if !page.lets_into(&context, resource, record.as_ref()) {
        return Err(laravel::abort(403));
    }
    let slug = &resource.info().slug;
    let here = match key {
        Some(key) => format!("/{slug}/{}/{}", crate::table::list::encode_segment(key), page.slug),
        None => format!("/{slug}/{}", page.slug),
    };
    if let Some(record) = record {
        context = context.about(page.record_of(resource, record));
    }
    export_page_rows(state, visit, (page, context, &here), (parts, request)).await
}

/// Which of a page's forms sent the request: the `_form` of a form with a handler.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct SentForm {
    #[serde(default, rename = "_form")]
    form: Option<String>,
}

/// What a page's form sent, given to its handler: the page's function runs again to build its
/// forms, and the form the request names takes it. Then back to the page with its notice, or
/// where the answer leads. `records` is the record of a record's page, read twice: for the page's
/// function and for the form's handler. With `next` it is a Precognition request, whose fields are
/// checked there.
pub(super) async fn page_submit<U: PanelUser>(
    state: &State,
    visit: Visit<U>,
    page: &crate::page::PageRegistration,
    records: (Option<crate::resource::Record>, Option<crate::resource::Record>),
    (mut parts, request): (Parts, &mut Request),
    next: Option<Next>,
) -> laravel::Result<Response> {
    let context = crate::page::ErasedPage::current(request)?;
    let about = |context: crate::page::ErasedPage, record: Option<crate::resource::Record>| match record {
        Some(record) => context.about(record),
        None => context,
    };
    let (record, again) = records;
    let sent = request.validate::<SentForm>().await?;
    let Some(name) = sent.form else {
        return Err(laravel::abort(405));
    };
    let mut built_from = parts.clone();
    built_from.extensions.insert(about(context.clone(), again));
    let built = (page.render)(built_from).await?;
    let Some((run, form)) =
        crate::block::Block::form_run(&built.blocks, &name).and_then(|form| Some((form.run.clone()?, form)))
    else {
        return Err(laravel::abort(404));
    };
    let shapes = Shapes {
        kinds: form::kinds(&form.fields),
        ..Shapes::default()
    };
    let typed = as_the_input_struct_reads_it(request, &shapes, (state, &visit.lang));
    if let Some(next) = next {
        let Some(check) = form.check else {
            return Err(laravel::abort(404));
        };
        let check = form::FormCheck::of(&form.fields, &[], check, &reader(state, &visit).names());
        return check_ahead(next, request, check, typed.refused(), (state, &visit.lang)).await;
    }
    if let Some(errors) = typed.refused() {
        typed.put_back(request);
        return Err(ValidationError::Invalid(errors).into());
    }
    parts.extensions.insert(about(context, record));
    let done = match run(parts, request).await {
        Ok(done) => done,
        Err(error) => {
            typed.put_back(request);
            return Err(error);
        }
    };
    let notices = done
        .notice
        .iter()
        .map(|notice| shown_notice(state, &visit.lang, notice))
        .collect();
    // The address the form was sent to, with the page's filters.
    let next = done.redirect.unwrap_or_else(|| page_address(request));
    back_with(&state.0, request, notices, next).await
}

/// The record a page of a resource is about, allowed for the user, or why not.
pub(super) async fn page_record(
    resource: &dyn AnyResource,
    page: &crate::page::PageRegistration,
    key: Option<&str>,
    request: &Request,
) -> laravel::Result<Option<crate::resource::Record>> {
    let record = match key {
        Some(key) => match resource.record_for_page(request, key).await? {
            Some((record, _)) => Some(record),
            None => return Err(laravel::abort(404)),
        },
        None => None,
    };
    let context = crate::page::ErasedPage::current(request)?;
    if !page.lets_into(&context, resource, record.as_ref()) {
        return Err(laravel::abort(403));
    }
    Ok(record.map(|record| page.record_of(resource, record)))
}

/// `POST {panel}/{resource}/{key}/{page}`: what a record's page's form sent.
pub(crate) async fn record_page_submit<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address(address): Address<(String, String, String)>,
    FormRequest(raw): FormRequest,
) -> laravel::Result<Response> {
    send_record_page(&auth, &state, address, raw, None).await
}

/// [`record_page_submit`], or with `next` a Precognition request.
pub(super) async fn send_record_page<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    (slug, key, name): (String, String, String),
    raw: laravel::axum::extract::Request,
    next: Option<Next>,
) -> laravel::Result<Response> {
    let (parts, mut request) = split(raw).await?;
    let visit = match enter(auth, state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let resource = resource_of(state, &visit, &slug)?;
    let Some(page) = state
        .0
        .resource_pages
        .get(&(slug.clone(), name))
        .filter(|page| page.record.is_some())
    else {
        return Err(laravel::abort(404));
    };
    let record = page_record(resource.as_ref(), page, Some(&key), &request).await?;
    // A form with a handler is found by running the page's function again, which takes a
    // record of its own.
    let again = if request.validate::<SentForm>().await?.form.is_some() {
        page_record(resource.as_ref(), page, Some(&key), &request).await?
    } else {
        None
    };
    page_submit(state, visit, page, (record, again), (parts, &mut request), next).await
}

/// `GET {panel}/`: the application's own page of it, or the panel's greeting and shortcuts.
pub(crate) async fn dashboard<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let Some(page) = state.0.dashboard else {
        return greeting(&auth, &state, &request).await;
    };
    let visit = match enter_page(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let head = serde_json::json!({});
    page_of_blocks(&state, visit, "/", page, About::default(), head, (parts, &request)).await
}

/// `POST {panel}/`: what a form of the application's own dashboard sent.
pub(crate) async fn dashboard_submit<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    FormRequest(raw): FormRequest,
) -> laravel::Result<Response> {
    send_dashboard(&auth, &state, raw, None).await
}

/// [`dashboard_submit`], or with `next` a Precognition request.
pub(super) async fn send_dashboard<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    raw: laravel::axum::extract::Request,
    next: Option<Next>,
) -> laravel::Result<Response> {
    let (parts, mut request) = split(raw).await?;
    let visit = match enter(auth, state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let Some(page) = state.0.dashboard else {
        return Err(laravel::abort(404));
    };
    page_submit(state, visit, page, (None, None), (parts, &mut request), next).await
}

/// The dashboard of a panel without one of the application's own.
async fn greeting<U: PanelUser>(auth: &Auth<U>, state: &State, request: &Request) -> laravel::Result<Response> {
    let visit = match enter(auth, state, request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let title = state.0.i18n.get(&visit.lang, "Dashboard", &[]);
    let mut data = shell::context(&state.0, &visit.visitor(), &Page { title, current: "/" });
    data["shortcuts"] = Value::Array(shortcuts(state, &visit, request).await?);
    Ok(view("navis::dashboard", data).into_response())
}

/// Puts the user's shortcuts into the blocks of them among `blocks`, worked out once.
async fn draw_shortcuts<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    blocks: &mut [crate::block::Block],
) -> laravel::Result<()> {
    let mut found = Vec::new();
    crate::block::Block::shortcuts_in(blocks, &mut found);
    if found.is_empty() {
        return Ok(());
    }
    let shortcuts = Value::Array(shortcuts(state, visit, request).await?);
    for block in found {
        block.set("shortcuts", shortcuts.clone());
    }
    Ok(())
}

/// The dashboard's shortcuts: each resource of the menu the user may see, in the menu's order,
/// with how many records they see (one count query each) and, when they may create one, the
/// address of its form.
async fn shortcuts<U>(state: &State, visit: &Visit<U>, request: &Request) -> laravel::Result<Vec<Value>> {
    let i18n = &state.0.i18n;
    let mut infos = Vec::new();
    for (_, nodes) in crate::menu::arranged(&state.0, &visit.resources, &visit.pages, &visit.items) {
        for node in nodes {
            infos.extend(node.link.resource());
            infos.extend(node.children.iter().filter_map(crate::menu::Link::resource));
        }
    }
    let mut shortcuts = Vec::new();
    for info in infos {
        let Some(resource) = state.0.resources.get(&info.slug) else {
            continue;
        };
        let url = state.0.url(&format!("/{}", info.slug));
        let count = resource.count(request).await?;
        let may_create = resource.may_create(request).await?;
        let create = match refusal::is_plain(&may_create) {
            false => serde_json::json!({
                "url": format!("{url}/create"),
                "label": info.create_label(i18n, &visit.lang),
                "refused": why(state, &visit.lang, &may_create),
            }),
            true => Value::Null,
        };
        shortcuts.push(serde_json::json!({
            "label": info.plural(i18n, &visit.lang),
            "icon": info.icon.svg("nv-icon"),
            "url": url,
            "count": crate::format::Formats::new(&visit.lang).number(count as f64, 0),
            "create": create,
        }));
    }
    Ok(shortcuts)
}

/// `GET {panel}/components`: every component, for checking the look. Debug builds only.
pub(crate) async fn gallery<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let page = Page {
        title: "Components".into(),
        current: "/components",
    };
    Ok(view("navis::gallery", shell::context(&state.0, &visit.visitor(), &page)).into_response())
}

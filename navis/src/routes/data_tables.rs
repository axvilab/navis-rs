//! A table of the application's own rows on a page of blocks: drawn at the state the page's
//! address asks for, and downloaded as CSV.

use super::*;

/// What the table of rows of a page was drawn at, or the redirect to where its user left it.
pub(super) enum RowsDrawn {
    /// The page has no table of rows, or it couldn't be read.
    Nothing,
    /// What the page's template draws the table with, as a resource's list page has it, and the
    /// address of what it shows, which the address bar takes.
    Shown(serde_json::Map<String, Value>, String),
    Reopened(Response),
}

/// Draws the table of rows among `blocks`, those of the page at `url`, at the state the page's
/// address asks for: its block marks its place, and the page holds what it is drawn with. When
/// reading the rows fails, the table says it couldn't be loaded and the error goes to the log.
pub(super) async fn draw_rows<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    blocks: &mut [crate::block::Block],
    url: &str,
) -> laravel::Result<RowsDrawn> {
    let Some(found) = crate::block::Block::data_table(blocks) else {
        return Ok(RowsDrawn::Nothing);
    };
    let name = found.data.name.clone();
    let data = Arc::clone(&found.data.data);
    let table = stored(state, &name)?;
    let choices = Choices::parse(request.cookie(&columns::cookie_name(&name)).as_deref());
    let plural = state.0.i18n.get(&visit.lang, table.plural(), &[]);
    let cx = visit.table_context(state, url, &plural, &choices);
    let asked = ListState::from_query(request.uri().query().unwrap_or(""));
    if let Some(left) = reopened_rows(visit, request, (table.as_ref(), &name), &asked, &cx)? {
        return Ok(RowsDrawn::Reopened(left));
    }
    let view = match table.list(data.as_ref(), request, &asked, &cx).await {
        Ok(view) => view,
        Err(error) => {
            laravel::report(error);
            found.failed();
            return Ok(RowsDrawn::Nothing);
        }
    };
    remember(visit, request, table.remembers(state.0.remember_lists), (&name, &view))?;
    let here = view.here_url.clone();
    let mut drawn = serde_json::to_value(view)?;
    crate::table::list::place_row_actions(&mut drawn);
    let mut page = serde_json::Map::new();
    page.insert("table".to_owned(), drawn);
    page.insert("list_url".to_owned(), Value::from(url));
    page.insert(
        "columns_url".to_owned(),
        Value::from(state.0.url(&format!("/columns/{name}"))),
    );
    page.insert("slug".to_owned(), Value::from(name));
    page.insert("edit_in".to_owned(), Value::from("page"));
    page.insert("view_in".to_owned(), Value::from("page"));
    Ok(RowsDrawn::Shown(page, here))
}

/// The table of the data named `name`, kept since the start.
pub(super) fn stored(state: &State, name: &str) -> laravel::Result<Arc<dyn AnyData>> {
    state
        .0
        .data_tables
        .get(name)
        .cloned()
        .ok_or_else(|| laravel::Error::msg(format!("Navis: the panel has no table of the data `{name}`")))
}

/// `GET {panel}/{page}/export`, or `GET {panel}/{page}/{key}/export` for a page with a key in its
/// address: the table of rows on the page, at the state the address asks for, as CSV, for whoever
/// may open the page, when the table offers that.
pub(super) async fn export_rows<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    (slug, key, page): (&str, Option<&str>, &crate::page::PageRegistration),
    (parts, request): (Parts, &Request),
) -> laravel::Result<Response> {
    let here = own_address(slug, page, key)?;
    if !visit.pages.iter().any(|seen| seen == slug) {
        return Err(laravel::abort(403));
    }
    let context = crate::page::ErasedPage::current(request)?;
    export_page_rows(state, visit, (page, context, &here), (parts, request)).await
}

/// The table of rows on `page`, built with `context`, at the page's address `here`, as CSV: what
/// its download button leads to on a page of the application's own, of a resource or of a record.
pub(super) async fn export_page_rows<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    (page, context, here): (&crate::page::PageRegistration, crate::page::ErasedPage, &str),
    (mut parts, request): (Parts, &Request),
) -> laravel::Result<Response> {
    parts.extensions.insert(context);
    let mut built = (page.render)(parts).await?;
    let Some(found) = crate::block::Block::data_table(&mut built.blocks) else {
        return Err(laravel::abort(404));
    };
    let name = found.data.name.clone();
    let table = stored(state, &name)?;
    let url = state.0.url(here);
    let choices = Choices::parse(request.cookie(&columns::cookie_name(&name)).as_deref());
    let plural = state.0.i18n.get(&visit.lang, table.plural(), &[]);
    let cx = visit.table_context(state, &url, &plural, &choices);
    let asked = ListState::from_query(request.uri().query().unwrap_or(""));
    match table.export(found.data.data.as_ref(), request, &asked, &cx).await? {
        Some(download) => Ok(download.into_response()),
        None => Err(laravel::abort(404)),
    }
}

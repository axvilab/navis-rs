//! The lists of records among the blocks of a page or of a resource's screen.

use super::*;

/// Works out the lists of records among `blocks`, each by its resource, as its own table does,
/// and takes out those of resources the user may not see. `ids` numbers the lists of the page,
/// and `live` names the live block that is fetched alone, else it is empty.
pub(super) async fn draw_record_lists<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    blocks: &mut Vec<crate::block::Block>,
    (ids, live): (&mut crate::block::ListIds, &str),
) -> laravel::Result<()> {
    let page = page_under(state, request);
    for list in ids.lists_in(blocks, live) {
        let drawn = match state.0.resources.get(list.records.slug) {
            Some(resource) if visit.resources.iter().any(|seen| seen == list.records.slug) => Some(
                record_list(
                    state,
                    visit,
                    (request, &page),
                    resource.as_ref(),
                    (&list.records, &list.id),
                )
                .await?,
            ),
            _ => None,
        };
        list.fill(drawn);
    }
    crate::block::Block::without_left_out(blocks);
    Ok(())
}

/// The page the lists are on, which their rows' actions and forms come back to: the one
/// `request` asks for, or, when it is drawn in answer to a form, the one the form was on.
fn page_under(state: &State, request: &Request) -> String {
    if request.method() == Method::GET {
        return page_address(request);
    }
    came_from(request)
        .and_then(|page| panel_page(state, request, local_part(page)))
        .unwrap_or_else(|| page_address(request))
}

/// What the list template reads of a list of records on `page`.
async fn record_list<U>(
    state: &State,
    visit: &Visit<U>,
    (request, page): (&Request, &str),
    resource: &dyn AnyResource,
    (asked, id): (&crate::block::Records, &str),
) -> laravel::Result<Value> {
    let info = resource.info();
    let url = state.0.url(&format!("/{}", info.slug));
    let plural = info.plural(&state.0.i18n, &visit.lang);
    // The columns the page names show whatever the user hid in the table.
    let choices = match asked.columns {
        Some(_) => Choices::default(),
        None => Choices::parse(request.cookie(&columns::cookie_name(&info.slug)).as_deref()),
    };
    let cx = ViewContext {
        lang: &visit.lang,
        i18n: &state.0.i18n,
        icons: &state.0.icons,
        now: laravel::now().timestamp(),
        zone: &state.0.timezone,
        url: &url,
        here: page,
        plural: &plural,
        columns: &choices,
        debounce: state.0.debounce,
        panel: &state.0,
        visible: &visit.resources,
    };
    let mut table = serde_json::to_value(resource.record_list(request, asked, &cx).await?)?;
    crate::table::list::place_row_actions(&mut table);
    let back = crate::table::list::encode(page);
    for row in table["rows"].as_array_mut().into_iter().flatten() {
        // The script tells the rows apart by it when the list is drawn again, so an action never
        // moves to the record that took its row's place.
        let key = crate::table::list::encode_segment(row["key"].as_str().unwrap_or_default());
        row["id"] = Value::from(format!("{id}-row-{key}"));
        for link in ["view_url", "edit_url"] {
            if let Some(url) = row[link].as_str() {
                row[link] = Value::from(format!("{url}?back={back}"));
            }
        }
    }
    Ok(serde_json::json!({
        "table": table,
        "id": id,
        "url": url,
        "slug": info.slug,
        "edit_in": resource.place(true).as_str(),
        "view_in": view_place(state, resource).as_str(),
        "back": page,
    }))
}

//! The writing of a file's rows, each through the form as if it was typed there. The open page asks
//! for one portion after another; closing it pauses the import, and its address goes on with it. A row
//! is never written twice: which one is begun is noted before it is.

use std::collections::HashSet;
use std::time::Instant;

use laravel::axum::body::Body;
use laravel::axum::extract::Request as RawRequest;
use laravel::http::Download;

use super::*;
use crate::action::Notice;
use crate::format::Formats;
use crate::import::{self, Held, Unsaved, Written, WrongRow};

/// After so many rows in a row that the server itself failed on, the import waits for the user.
const MOST_FAILING: usize = 10;

/// `GET {panel}/{resource}/_import/{id}/write`: how far the writing has come, and what wasn't saved.
pub(crate) async fn import_written<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, id)): Address<(String, String)>,
    raw: RawRequest,
) -> laravel::Result<Response> {
    let (_, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let ready = match ready(&state, &visit, (&slug, &id), &request).await? {
        Ok(ready) => ready,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let Some(written) = import::written(&id).await? else {
        return Ok(Redirect::to(state.0.url(&format!("/{slug}/_import/{id}/check"))).into_response());
    };
    write_page(&state, &visit, &ready, (&id, &written), false).await
}

/// What the buttons of the check's page and of this one send.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct WriteSent {
    #[serde(default, rename = "_start")]
    start: Option<String>,
    /// After a stop.
    #[serde(default, rename = "_again")]
    again: Option<String>,
}

/// `POST {panel}/{resource}/_import/{id}/write`: starts the writing, or writes the next rows.
pub(crate) async fn import_write<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, id)): Address<(String, String)>,
    raw: RawRequest,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let visit = Arc::new(visit);
    let sent: WriteSent = request.validate().await?;
    let page = state.0.url(&format!("/{slug}/_import/{id}/write"));
    // Whose the file is, before anything is done with it.
    let ready = match ready(&state, &visit, (&slug, &id), &request).await? {
        Ok(ready) => ready,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let held = Held::take(&id);
    let busy = held.is_none();
    if let Some(held) = held {
        if import::written(&id).await?.is_none() {
            if sent.start.is_none() || !start(&id, &ready).await? {
                return Ok(Redirect::to(state.0.url(&format!("/{slug}/_import/{id}/check"))).into_response());
            }
            return Ok(Redirect::to(page).into_response());
        }
        // Goes on to its end when the user closes the page meanwhile.
        let (state, visit) = (state.0.clone(), Arc::clone(&visit));
        let (slug, id) = (slug.clone(), id.clone());
        let again = sent.again.is_some();
        laravel::task::spawn(async move {
            let _held = held;
            portion(&State(state), &visit, (&slug, &id), &parts, again).await
        })
        .await??;
    }
    let Some(written) = import::written(&id).await? else {
        return Ok(Redirect::to(page).into_response());
    };
    write_page(&state, &visit, &ready, (&id, &written), busy).await
}

/// Starts the writing of a file whose check is over: the rows that are wrong stay out of it.
async fn start(id: &str, ready: &Ready<'_>) -> laravel::Result<bool> {
    let checked = import::checked(id).await?;
    let rows = &ready.sheet.rows;
    if checked.done < rows.len() {
        return Ok(false);
    }
    let at = |line: u64| rows.iter().position(|row| row.line == line);
    let wrong = checked.wrong.into_iter();
    let unsaved: Vec<Unsaved> = wrong
        .filter_map(|row| Some(Unsaved { at: at(row.line)?, row }))
        .collect();
    import::save_unsaved(id, &unsaved).await?;
    import::save_written(id, &Written::default()).await?;
    Ok(true)
}

/// Writes rows for as long as one request may.
async fn portion<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    (slug, id): (&str, &str),
    parts: &Parts,
    again: bool,
) -> laravel::Result<()> {
    let started = Instant::now();
    let (_, request) = split(RawRequest::from_parts(parts.clone(), Body::empty())).await?;
    let Ok(ready) = ready(state, visit, (slug, id), &request).await? else {
        return Ok(());
    };
    let Some(mut written) = import::written(id).await? else {
        return Ok(());
    };
    let all = &ready.sheet.rows;
    if written.done >= all.len() || (written.failing >= MOST_FAILING && !again) {
        return Ok(());
    }
    if again {
        written.failing = 0;
    }
    let text = |key: &str| state.0.i18n.get(&visit.lang, key, &[]);
    let mut unsaved = import::unsaved(id).await?;
    let unsaved_row = |at: usize, problems: Vec<(String, String)>| Unsaved {
        at,
        row: WrongRow {
            line: all[at].line,
            name: name_of(&ready, &all[at]).to_owned(),
            problems,
        },
    };
    if written.begun {
        let why =
            text("The server stopped at this row, which may have been saved: look for it before importing it again.");
        unsaved.push(unsaved_row(written.done, vec![(String::new(), why)]));
        import::save_unsaved(id, &unsaved).await?;
        written.done += 1;
        written.begun = false;
    }
    let left_out: HashSet<usize> = unsaved.iter().map(|row| row.at).collect();
    let mut rows = Rows::new(state, visit, &ready, &request).await?;
    while written.done < all.len() && written.failing < MOST_FAILING && started.elapsed() < PORTION {
        let at = written.done;
        if !left_out.contains(&at) {
            written.begun = true;
            import::save_written(id, &written).await?;
            let problems = match rows.write(parts, at, &all[at]).await {
                Ok(problems) => {
                    written.failing = 0;
                    problems
                }
                // The user may no longer do it: nothing was saved.
                Err(error) if error.status().is_client_error() => {
                    written.begun = false;
                    import::save_written(id, &written).await?;
                    return Err(error);
                }
                Err(error) => {
                    tracing::error!(
                        "Navis: the row at line {} of an import wasn't saved: {error:?}",
                        all[at].line
                    );
                    written.failing += 1;
                    vec![(String::new(), text("The server couldn't save this row."))]
                }
            };
            if !problems.is_empty() {
                unsaved.push(unsaved_row(at, problems));
                import::save_unsaved(id, &unsaved).await?;
            }
        }
        written.done += 1;
        written.begun = false;
    }
    import::save_written(id, &written).await?;
    if written.done >= all.len() && state.0.bell {
        tell(state, visit, &ready, id, unsaved.len()).await;
    }
    Ok(())
}

/// Keeps the news of the end in the bell.
async fn tell<U: PanelUser>(state: &State, visit: &Visit<U>, ready: &Ready<'_>, id: &str, unsaved: usize) {
    let info = ready.resource.info();
    let (i18n, lang) = (&state.0.i18n, visit.lang.as_str());
    let notice = Notice::new(i18n.get(lang, "The import is over", &[]))
        .color(if unsaved == 0 { Color::Success } else { Color::Warning })
        .body(format!(
            "{}: {}",
            info.plural(i18n, lang),
            sum(state, &visit.lang, ready, unsaved)
        ))
        .link(
            i18n.get(lang, "Open", &[]),
            state.0.url(&format!("/{}/_import/{id}/write", info.slug)),
        );
    if let Err(error) = notice.keep_for(visit.user.as_ref()).await {
        tracing::warn!("Navis: the notice of an import wasn't kept: {error}");
    }
}

fn sum(state: &State, lang: &str, ready: &Ready<'_>, unsaved: usize) -> String {
    let number = |count: usize| Formats::new(lang).number(count as f64, 0);
    let saved = ready.sheet.rows.len() - unsaved;
    let values = [("saved", number(saved)), ("unsaved", number(unsaved))];
    state.0.i18n.get(lang, "Saved: :saved. Not saved: :unsaved.", &values)
}

async fn write_page<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    ready: &Ready<'_>,
    (id, written): (&str, &Written),
    busy: bool,
) -> laravel::Result<Response> {
    let total = ready.sheet.rows.len();
    let finished = written.done >= total;
    let unsaved = import::unsaved(id).await?;
    let mut data = import_page(state, visit, ready, id);
    data["finished"] = Value::from(finished);
    data["stopped"] = Value::from(!finished && written.failing >= MOST_FAILING);
    data["busy"] = Value::from(busy);
    data["progress"] = serde_json::json!({
        "label": state.0.i18n.get(&visit.lang, "Saving the rows", &[]),
        "done": written.done,
        "failed": 0,
        "total": total,
    });
    data["sum"] = Value::from(sum(state, &visit.lang, ready, unsaved.len()));
    let mut rows: Vec<&WrongRow> = unsaved.iter().map(|unsaved| &unsaved.row).collect();
    rows.sort_by_key(|row| row.line);
    list_rows(&mut data, visit, &rows);
    Ok(view("navis::import.write", data).into_response())
}

/// `GET {panel}/{resource}/_import/{id}/unsaved`: the rows that weren't saved as a file of their own,
/// with why in its last column, to be put right and imported again.
pub(crate) async fn import_unsaved<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, id)): Address<(String, String)>,
    raw: RawRequest,
) -> laravel::Result<Response> {
    let (_, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let ready = match ready(&state, &visit, (&slug, &id), &request).await? {
        Ok(ready) => ready,
        Err(elsewhere) => return Ok(elsewhere),
    };
    let mut unsaved = import::unsaved(&id).await?;
    unsaved.sort_by_key(|row| row.at);
    // A password never goes back into a file.
    let secret: HashSet<usize> = ready
        .fields
        .iter()
        .filter(|field| field.control == "password")
        .filter_map(|field| ready.waiting.columns.get(field.name).copied())
        .collect();
    let mut writer = csv::WriterBuilder::new()
        .flexible(true)
        .delimiter(u8::try_from(ready.waiting.separator).unwrap_or(b','))
        .terminator(csv::Terminator::CRLF)
        .from_writer("\u{feff}".as_bytes().to_vec());
    let why = state.0.i18n.get(&visit.lang, "What is wrong", &[]);
    let width = ready.sheet.headings.len();
    let headings = ready.sheet.headings.iter().map(String::as_str);
    writer.write_record(headings.chain([why.as_str()]))?;
    for Unsaved { at, row } in &unsaved {
        let Some(cells) = ready.sheet.rows.get(*at).map(|row| &row.cells) else {
            continue;
        };
        let cells = (0..width).map(|at| match cells.get(at) {
            Some(cell) if !secret.contains(&at) => crate::table::export::never_a_formula(cell),
            _ => String::new(),
        });
        let said = row.problems.iter().map(|(field, message)| match field.as_str() {
            "" => message.clone(),
            field => format!("{field}: {message}"),
        });
        let said = crate::table::export::never_a_formula(&said.collect::<Vec<_>>().join(" "));
        writer.write_record(cells.chain([said]))?;
    }
    let bytes = writer
        .into_inner()
        .map_err(|error| laravel::Error::msg(error.to_string()))?;
    Ok(Download::new(format!("{slug}-unsaved.csv"), bytes)
        .content_type("text/csv; charset=utf-8")
        .into_response())
}

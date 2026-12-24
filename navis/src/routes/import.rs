//! Importing records from a CSV file: the page that takes the file, and the one that says which of
//! its columns goes to which field.

use std::collections::BTreeMap;

use laravel::http::{Download, UploadedFile};

use super::*;
use crate::form::FieldView;
use crate::format::Formats;
use crate::import::cell::{DateOrder, Decimal, Guess};
use crate::import::file::{self, Sheet, Unreadable};
use crate::import::{self, Waiting};
use crate::table::export::BOM;

/// How many values of a column the page shows.
const SAMPLES: usize = 3;

/// The resource at `slug`, when it takes files and the user may create its records, with the fields
/// of its form that a file fills and the labels of those it can't.
pub(super) async fn importing<'a, U: PanelUser>(
    state: &'a State,
    visit: &Visit<U>,
    slug: &str,
    request: &Request,
) -> laravel::Result<(&'a Arc<dyn AnyResource>, Vec<FieldView>, Vec<String>)> {
    let resource = resource_of(state, visit, slug)?;
    let Some(import) = resource.import() else {
        return Err(laravel::abort(404));
    };
    if import.adds {
        let may_create = resource.may_create(request).await?;
        if !may_create.allowed() {
            return Err(refusal::error(&may_create));
        }
    }
    let sections = resource.new_form(request, reader(state, visit)).await?;
    let (mut fields, mut missing) = import::fields(sections);
    if let Some(by) = import.by {
        // A record there is has the rest already.
        for field in &mut fields {
            field.required = field.name == by.name;
        }
        if !import.adds {
            missing.clear();
        }
    }
    Ok((resource, fields, missing))
}

/// The columns of `sheet` found for `fields`.
fn columns_for<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    (fields, sheet): (&[FieldView], &Sheet),
) -> BTreeMap<String, usize> {
    let english = Reader {
        lang: "en",
        ..reader(state, visit)
    };
    import::match_columns(fields, &resource.field_labels(&english.names()), sheet)
}

/// A file of `records` for a spreadsheet to open.
pub(super) fn csv_file(name: String, separator: char, records: &[Vec<String>]) -> laravel::Result<Response> {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(u8::try_from(separator).unwrap_or(b','))
        .terminator(csv::Terminator::CRLF)
        .from_writer(BOM.as_bytes().to_vec());
    for record in records {
        writer.write_record(record)?;
    }
    let bytes = writer
        .into_inner()
        .map_err(|error| laravel::Error::msg(error.to_string()))?;
    Ok(Download::new(name, bytes)
        .content_type("text/csv; charset=utf-8")
        .into_response())
}

/// The data of a page of the import, under the resource's list.
pub(super) fn page_of<U: PanelUser>(state: &State, visit: &Visit<U>, resource: &dyn AnyResource) -> Value {
    let info = resource.info();
    let (i18n, lang) = (&state.0.i18n, visit.lang.as_str());
    let plural = info.plural(i18n, lang);
    let title = i18n.get(lang, "Import from CSV", &[]);
    let current = format!("/{}", info.slug);
    let list_url = state.0.url(&current);
    let page = Page {
        title: title.clone(),
        current: &current,
    };
    let mut data = shell::context(&state.0, &visit.visitor(), &page);
    data["breadcrumbs"] = serde_json::json!([{ "label": plural, "url": list_url }, { "label": title, "url": null }]);
    data["back"] = serde_json::json!({ "label": plural, "url": list_url });
    data["import_url"] = Value::from(format!("{list_url}/_import"));
    data["list_url"] = Value::from(list_url);
    data["problem"] = Value::Null;
    data
}

/// `GET {panel}/{resource}/_import`: takes the file.
pub(crate) async fn import_file<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address(slug): Address<String>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (_, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let (resource, _, missing) = importing(&state, &visit, &slug, &request).await?;
    Ok(file_page(&state, &visit, resource.as_ref(), &missing, None))
}

fn file_page<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    missing: &[String],
    problem: Option<String>,
) -> Response {
    let mut data = page_of(state, visit, resource);
    let rows = Formats::new(&visit.lang).count(file::MOST_ROWS);
    let megabytes = file::MOST_MEGABYTES.to_string();
    let limits = [("rows", rows), ("megabytes", megabytes)];
    data["limits"] = Value::from(
        state
            .0
            .i18n
            .get(&visit.lang, "Up to :rows rows and :megabytes MB.", &limits),
    );
    data["missing"] = Value::from(missing.join(", "));
    let status = problem.as_ref().map(|_| StatusCode::UNPROCESSABLE_ENTITY);
    data["problem"] = Value::from(problem);
    let response = view("navis::import.file", data).into_response();
    match status {
        Some(status) => response.with_status(status),
        None => response,
    }
}

/// `GET {panel}/{resource}/_import/example`: a file with the form's fields as its headings.
pub(crate) async fn import_example<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address(slug): Address<String>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (_, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let (_, fields, _) = importing(&state, &visit, &slug, &request).await?;
    let headings = fields.into_iter().map(|field| field.label).collect();
    csv_file(format!("{slug}.csv"), ',', &[headings])
}

#[laravel::input]
#[validate(anyone)]
pub(crate) struct FileSent {
    file: Option<UploadedFile>,
}

/// `POST {panel}/{resource}/_import`: keeps the file and goes on to its columns.
pub(crate) async fn import_upload<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address(slug): Address<String>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (_, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let (resource, fields, missing) = importing(&state, &visit, &slug, &request).await?;
    let again = |problem: String| Ok(file_page(&state, &visit, resource.as_ref(), &missing, Some(problem)));
    let sent: FileSent = request.validate().await?;
    let Some(sent) = sent.file.filter(|file| file.size() > 0) else {
        return again(state.0.i18n.get(&visit.lang, "Choose a file.", &[]));
    };
    let bytes = sent.bytes().await?;
    let encoding = file::guess_encoding(&bytes, &visit.lang);
    let read = file::decode(&bytes, encoding).and_then(|text| {
        let separator = file::guess_separator(&text);
        Ok((separator, file::read(&text, separator)?))
    });
    let (separator, sheet) = match read {
        Ok(read) => read,
        Err(why) => return again(said(&state, &visit.lang, &why)),
    };
    let columns = columns_for(&state, &visit, resource.as_ref(), (&fields, &sheet));
    let waiting = Waiting {
        user: key_of(visit.user.as_ref())?,
        resource: slug.clone(),
        name: sent.client_name().to_owned(),
        encoding: encoding.to_owned(),
        separator,
        columns,
        decimal: None,
        dates: None,
    };
    let id = import::keep(bytes, &waiting).await?;
    Ok(Redirect::to(state.0.url(&format!("/{slug}/_import/{id}"))).into_response())
}

/// Why a file can't be read, in the user's language.
fn said(state: &State, lang: &str, why: &Unreadable) -> String {
    let text = |key: &str, values: &[(&str, String)]| state.0.i18n.get(lang, key, values);
    let number = |count: usize| Formats::new(lang).count(count);
    match why {
        Unreadable::NotCsv => text(
            "This isn't a CSV file. In a spreadsheet, choose “Save as”, then CSV.",
            &[],
        ),
        Unreadable::NoRows => text("The file has no rows under its headings.", &[]),
        Unreadable::TooMany(count) => text(
            "The file has :count rows, and one import takes up to :rows.",
            &[("count", number(*count)), ("rows", number(file::MOST_ROWS))],
        ),
    }
}

/// `GET {panel}/{resource}/_import/{id}`: which column of the file goes to which field.
pub(crate) async fn import_columns<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, id)): Address<(String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (_, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let (resource, fields, _) = importing(&state, &visit, &slug, &request).await?;
    let Some((waiting, bytes)) = import::find(&id, &key_of(visit.user.as_ref())?, &slug).await? else {
        return Err(laravel::abort(404));
    };
    if let Some(elsewhere) = to_writing(&state, (&slug, &id)).await? {
        return Ok(elsewhere);
    }
    let sheet = waiting.sheet(&bytes);
    Ok(columns_page(
        &state,
        &visit,
        resource.as_ref(),
        (&id, &waiting),
        &fields,
        sheet,
        false,
    ))
}

/// What the page of the columns sends: how to read the file, and a column's place for each field.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct ColumnsSent {
    #[serde(default)]
    encoding: String,
    #[serde(default)]
    separator: String,
    /// Nothing while the page asks for it.
    decimal: Option<String>,
    dates: Option<String>,
    #[serde(default)]
    columns: BTreeMap<String, Option<usize>>,
    /// The button that goes on, and not a change of a choice.
    #[serde(default, rename = "_next")]
    next: Option<String>,
}

/// `POST {panel}/{resource}/_import/{id}`: keeps what was chosen, and shows the page as it is now.
pub(crate) async fn import_choose<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    Address((slug, id)): Address<(String, String)>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (_, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let (resource, fields, _) = importing(&state, &visit, &slug, &request).await?;
    let Some((mut waiting, bytes)) = import::find(&id, &key_of(visit.user.as_ref())?, &slug).await? else {
        return Err(laravel::abort(404));
    };
    if let Some(elsewhere) = to_writing(&state, (&slug, &id)).await? {
        return Ok(elsewhere);
    }
    let sent: ColumnsSent = request.validate().await?;
    let encoding = file::ENCODINGS.into_iter().find(|known| *known == sent.encoding);
    let encoding = encoding.unwrap_or(&waiting.encoding).to_owned();
    let separator = file::SEPARATORS
        .into_iter()
        .find(|known| known.to_string() == sent.separator);
    let separator = separator.unwrap_or(waiting.separator);
    let read_anew = (&encoding, separator) != (&waiting.encoding, waiting.separator);
    waiting.encoding = encoding;
    waiting.separator = separator;
    let sheet = waiting.sheet(&bytes);
    if let Ok(sheet) = &sheet {
        // Only what differs from what the values told is a choice: other columns may tell another.
        let told = waiting.guess(&fields, sheet);
        waiting.decimal = chosen(sent.decimal.as_deref(), told.0).filter(|_| !read_anew);
        waiting.dates = chosen(sent.dates.as_deref(), told.1).filter(|_| !read_anew);
        // Read another way the file has other columns, so they are matched again.
        waiting.columns = if read_anew {
            columns_for(&state, &visit, resource.as_ref(), (&fields, sheet))
        } else {
            let known = |name: &String| fields.iter().any(|field| field.name == name);
            let chosen = sent.columns.into_iter().filter(|(name, _)| known(name));
            chosen
                .filter_map(|(name, at)| Some((name, at.filter(|at| *at < sheet.headings.len())?)))
                .collect()
        };
    }
    import::save(&id, &waiting).await?;
    let next = sent.next.is_some();
    if next
        && sheet
            .as_ref()
            .is_ok_and(|sheet| complete(&waiting, &fields, waiting.guess(&fields, sheet)))
    {
        return Ok(Redirect::to(state.0.url(&format!("/{slug}/_import/{id}/check"))).into_response());
    }
    Ok(columns_page(
        &state,
        &visit,
        resource.as_ref(),
        (&id, &waiting),
        &fields,
        sheet,
        next,
    ))
}

/// What was sent as `value`, unless the file's values say the same.
fn chosen<T: serde::de::DeserializeOwned + PartialEq + Copy>(value: Option<&str>, told: Guess<T>) -> Option<T> {
    let value: T = serde_json::from_value(Value::from(value?)).ok()?;
    (told != Guess::Known(value)).then_some(value)
}

/// The select of how the file writes something: what its values told or the user chose; nothing
/// when no value can be read two ways.
fn way_select<T: serde::Serialize + Copy>(
    told: Guess<T>,
    chosen: Option<T>,
    options: &[(T, String)],
    asked: bool,
) -> Value {
    let value = match told {
        Guess::Unneeded => return Value::Null,
        Guess::Known(known) => Some(chosen.unwrap_or(known)),
        Guess::Unclear => chosen,
    };
    let options: Vec<Value> = options
        .iter()
        .map(|(value, label)| serde_json::json!({ "value": value, "label": label }))
        .collect();
    serde_json::json!({ "value": value, "options": options, "missing": asked && value.is_none() })
}

/// Whether nothing is left to choose: each required field has its column, and it is known how the
/// file writes its numbers and dates.
pub(super) fn complete(
    waiting: &Waiting,
    fields: &[FieldView],
    (decimal, dates): (Guess<Decimal>, Guess<DateOrder>),
) -> bool {
    fields
        .iter()
        .all(|field| !field.required || waiting.columns.contains_key(field.name))
        && (decimal != Guess::Unclear || waiting.decimal.is_some())
        && (dates != Guess::Unclear || waiting.dates.is_some())
}

/// The page of the columns; `asked` for what is still to choose after the button that goes on.
fn columns_page<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    resource: &dyn AnyResource,
    (id, waiting): (&str, &Waiting),
    fields: &[FieldView],
    sheet: Result<Sheet, Unreadable>,
    asked: bool,
) -> Response {
    let text = |key: &str| state.0.i18n.get(&visit.lang, key, &[]);
    let mut data = page_of(state, visit, resource);
    data["columns_url"] = Value::from(format!("{}/{id}", data["import_url"].as_str().unwrap_or_default()));
    data["file_name"] = Value::from(waiting.name.as_str());
    data["encoding"] = Value::from(waiting.encoding.as_str());
    data["encodings"] = file::ENCODINGS
        .iter()
        .map(|name| serde_json::json!({ "value": name, "label": name }))
        .collect();
    data["separator"] = Value::from(waiting.separator.to_string());
    data["separators"] = file::SEPARATORS
        .iter()
        .zip(["Comma", "Semicolon", "Tab", "Vertical bar"])
        .map(|(separator, name)| serde_json::json!({ "value": separator.to_string(), "label": text(name) }))
        .collect();
    data["decimal"] = Value::Null;
    data["dates"] = Value::Null;
    data["fields"] = Value::Array(Vec::new());
    data["unused"] = Value::Null;
    data["rows"] = Value::Null;
    let sheet = match sheet {
        Ok(sheet) => sheet,
        Err(why) => {
            data["problem"] = Value::from(said(state, &visit.lang, &why));
            return view("navis::import.columns", data).into_response();
        }
    };
    let heading = |at: usize| match sheet.headings.get(at).map(String::as_str) {
        Some("") | None => {
            let number = [("number", (at + 1).to_string())];
            state.0.i18n.get(&visit.lang, "Column :number", &number)
        }
        Some(heading) => heading.to_owned(),
    };
    let options: Vec<Value> = (0..sheet.headings.len())
        .map(|at| serde_json::json!({ "value": at.to_string(), "label": heading(at) }))
        .collect();
    data["fields"] = fields
        .iter()
        .map(|field| {
            let at = waiting.columns.get(field.name).copied();
            let missing = asked && field.required && at.is_none();
            serde_json::json!({
                "name": field.name,
                "label": field.label,
                "required": field.required,
                "column": at.map(|at| at.to_string()),
                "samples": at.map(|at| sheet.samples(at, SAMPLES)).unwrap_or_default(),
                "missing": missing,
            })
        })
        .collect();
    data["options"] = Value::Array(options);
    let (decimal, dates) = waiting.guess(fields, &sheet);
    let decimal_options = [(Decimal::Point, text("Point")), (Decimal::Comma, text("Comma"))];
    let date_options = [
        (DateOrder::Day, text("Day, month, year")),
        (DateOrder::Month, text("Month, day, year")),
    ];
    data["decimal"] = way_select(decimal, waiting.decimal, &decimal_options, asked);
    data["dates"] = way_select(dates, waiting.dates, &date_options, asked);
    let unused: Vec<String> = (0..sheet.headings.len())
        .filter(|at| !waiting.columns.values().any(|taken| taken == at))
        .map(heading)
        .collect();
    data["unused"] = Value::from(unused.join(", "));
    let count = Formats::new(&visit.lang).count(sheet.rows.len());
    data["rows"] = Value::from(count);
    let response = view("navis::import.columns", data).into_response();
    // It would have gone on, had nothing been left to choose.
    if asked {
        return response.with_status(StatusCode::UNPROCESSABLE_ENTITY);
    }
    response
}

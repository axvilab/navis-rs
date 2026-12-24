//! The check of a file's rows before anything is written: each goes through the form's own checks as
//! if it was typed there. A long file is checked in portions, which the open page asks for one after
//! another, so no request takes long.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use laravel::axum::body::Body;
use laravel::axum::extract::Request as RawRequest;
use laravel::http::HeaderValue;

use super::cells::{Laid, lay_change};
use super::field_actions::{refused_picks, sent_picks};
use super::save::{
    Conditions, FormSent, as_the_input_struct_reads_it, put_stand_ins, resource_shapes, with_whole_morphs,
    without_unsent,
};
use super::waits::given_to;
use super::*;
use crate::form::{FieldView, FormCheck, Wait};
use crate::format::Formats;
use crate::import::cell::{self, DateOrder, Decimal, Guess};
use crate::import::file::{self, Row, Sheet};
use crate::import::{self, Checked, Waiting, WrongRow};
use crate::resource::Pick;

/// How long one request goes on with new rows.
pub(super) const PORTION: Duration = Duration::from_secs(2);
/// How many wrong rows the page lists.
const LISTED: usize = 100;
/// Related records are read all at once up to this many, and looked for one by one above it.
const MOST_RELATED: u64 = 5_000;
/// How many of an enum's values a message names.
const NAMED: usize = 8;

/// A file of the user's, ready to be checked.
pub(super) struct Ready<'a> {
    pub resource: &'a dyn AnyResource,
    pub fields: Vec<FieldView>,
    pub waiting: Waiting,
    pub sheet: Sheet,
}

/// The file `id`, or where to go when something about its columns is still to choose.
pub(super) async fn ready<'a, U: PanelUser>(
    state: &'a State,
    visit: &Visit<U>,
    (slug, id): (&str, &str),
    request: &Request,
) -> laravel::Result<Result<Ready<'a>, Response>> {
    let (resource, fields, _) = importing(state, visit, slug, request).await?;
    let Some((waiting, bytes)) = import::find(id, &key_of(visit.user.as_ref())?, slug).await? else {
        return Err(laravel::abort(404));
    };
    let sheet = file::decode(&bytes, &waiting.encoding).and_then(|text| file::read(&text, waiting.separator));
    Ok(match sheet {
        Ok(sheet) if complete(&waiting, &fields, &sheet) => Ok(Ready {
            resource,
            fields,
            waiting,
            sheet,
        }),
        _ => Err(Redirect::to(state.0.url(&format!("/{slug}/_import/{id}"))).into_response()),
    })
}

/// Where a file is whose rows are being written, or were: they aren't written again.
pub(super) async fn begun(state: &State, (slug, id): (&str, &str)) -> laravel::Result<Option<Response>> {
    let page = || Redirect::to(state.0.url(&format!("/{slug}/_import/{id}/write"))).into_response();
    Ok(import::written(id).await?.map(|_| page()))
}

/// `GET {panel}/{resource}/_import/{id}/check`: how far the check has come, and what is wrong.
pub(crate) async fn import_checked<U: PanelUser>(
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
    if let Some(elsewhere) = begun(&state, (&slug, &id)).await? {
        return Ok(elsewhere);
    }
    let checked = import::checked(&id).await?;
    Ok(check_page(&state, &visit, &ready, &id, &checked))
}

/// `POST {panel}/{resource}/_import/{id}/check`: checks the next rows.
pub(crate) async fn import_check<U: PanelUser>(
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
    let ready = match ready(&state, &visit, (&slug, &id), &request).await? {
        Ok(ready) => ready,
        Err(elsewhere) => return Ok(elsewhere),
    };
    if let Some(elsewhere) = begun(&state, (&slug, &id)).await? {
        return Ok(elsewhere);
    }
    let mut checked = import::checked(&id).await?;
    if checked.done < ready.sheet.rows.len() {
        let started = Instant::now();
        let mut rows = Rows::new(&state, &visit, &ready, &request).await?;
        for (at, row) in ready.sheet.rows.iter().enumerate().skip(checked.done) {
            let (changes, problems) = rows.problems(&parts, at, row).await?;
            if problems.is_empty() {
                checked.changes += usize::from(changes);
            } else {
                checked.wrong.push(WrongRow {
                    line: row.line,
                    name: name_of(&ready, row).to_owned(),
                    problems,
                });
            }
            checked.done += 1;
            if started.elapsed() > PORTION {
                break;
            }
        }
        import::save_checked(&id, &checked).await?;
    }
    Ok(check_page(&state, &visit, &ready, &id, &checked))
}

/// The row's value for the first field that has a column.
pub(super) fn name_of<'a>(ready: &Ready<'_>, row: &'a Row) -> &'a str {
    let mut columns = ready
        .fields
        .iter()
        .filter_map(|field| ready.waiting.columns.get(field.name));
    columns
        .next()
        .and_then(|at| row.cells.get(*at))
        .map_or("", String::as_str)
}

fn check_page<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    ready: &Ready<'_>,
    id: &str,
    checked: &Checked,
) -> Response {
    let number = |count: usize| Formats::new(&visit.lang).number(count as f64, 0);
    let total = ready.sheet.rows.len();
    let mut data = import_page(state, visit, ready, id);
    data["finished"] = Value::from(checked.done >= total);
    data["progress"] = serde_json::json!({
        "label": state.0.i18n.get(&visit.lang, "Checking the rows", &[]),
        "done": checked.done,
        "failed": 0,
        "total": total,
    });
    let good = checked.done - checked.wrong.len();
    data["good"] = Value::from((good > 0).then(|| number(good)));
    let wrong = ("wrong", number(checked.wrong.len()));
    let text = |key: &str, values: &[(&str, String)]| state.0.i18n.get(&visit.lang, key, values);
    data["matches"] = Value::from(ready.resource.import().is_some_and(|import| import.by.is_some()));
    data["good_and_wrong"] = Value::from(if ready.resource.import().is_some_and(|import| import.by.is_some()) {
        let (added, changed) = (number(good - checked.changes), number(checked.changes));
        text(
            "New: :added. To change: :changed. To fix: :wrong.",
            &[("added", added), ("changed", changed), wrong],
        )
    } else {
        text(
            "Ready to import: :good. To fix: :wrong.",
            &[("good", number(good)), wrong],
        )
    });
    list_rows(&mut data, visit, &checked.wrong.iter().collect::<Vec<_>>());
    view("navis::import.check", data).into_response()
}

/// The data the pages of a file on its way have in common.
pub(super) fn import_page<U: PanelUser>(state: &State, visit: &Visit<U>, ready: &Ready<'_>, id: &str) -> Value {
    let mut data = page_of(state, visit, ready.resource);
    let url = format!("{}/{id}", data["import_url"].as_str().unwrap_or_default());
    for page in ["check", "write", "unsaved"] {
        data[format!("{page}_url")] = Value::from(format!("{url}/{page}"));
    }
    data["columns_url"] = Value::from(url);
    data["file_name"] = Value::from(ready.waiting.name.as_str());
    data["rows"] = Value::from(Formats::new(&visit.lang).number(ready.sheet.rows.len() as f64, 0));
    let mut named = ready.fields.iter();
    let named = named.find(|field| ready.waiting.columns.contains_key(field.name));
    data["named"] = Value::from(named.map(|field| field.label.as_str()));
    data
}

/// Puts the first of `rows` and what is wrong with them into the data of a page.
pub(super) fn list_rows<U>(data: &mut Value, visit: &Visit<U>, rows: &[&WrongRow]) {
    data["wrong_rows"] = rows
        .iter()
        .take(LISTED)
        .map(|row| {
            let problems: Vec<Value> = row
                .problems
                .iter()
                .map(|(field, message)| serde_json::json!({ "field": field, "message": message }))
                .collect();
            serde_json::json!({ "line": row.line, "name": row.name, "problems": problems })
        })
        .collect();
    let more = rows.len() > LISTED;
    data["listed"] = Value::from(more.then(|| Formats::new(&visit.lang).number(LISTED as f64, 0)));
}

/// A row's request, ready to be checked or saved.
struct Prepared {
    request: Request,
    /// The fields hidden by what others hold.
    hidden: Vec<&'static str>,
    /// What is wrong with it before the input struct reads it.
    wrong: InvalidInput,
    /// The record it changes, and the columns it changes there.
    change: Option<(String, Vec<&'static str>)>,
}

impl Prepared {
    /// Of a row that goes no further.
    fn refused(request: Request, wrong: InvalidInput) -> Self {
        Self {
            request,
            hidden: Vec::new(),
            wrong,
            change: None,
        }
    }
}

/// Checks or saves the rows of one request.
pub(super) struct Rows<'a, U> {
    state: &'a State,
    visit: &'a Visit<U>,
    ready: &'a Ready<'a>,
    /// The request that asked for the check.
    request: &'a Request,
    /// Of the form for a new record, when rows may be new ones.
    check: Option<FormCheck>,
    labels: Vec<(std::borrow::Cow<'static, str>, crate::i18n::Label)>,
    waits: Vec<Wait>,
    decimal: Option<Decimal>,
    dates: Option<DateOrder>,
    /// The columns whose values no two records share.
    unique: Vec<&'static str>,
    /// For each field whose values are unique, the row that has each of them first.
    first: Vec<(&'static str, HashMap<String, usize>)>,
    related: HashMap<(&'static str, Option<String>), Related>,
}

/// The records a field may name: all of them, by their titles, or too many to have here.
enum Related {
    All(HashMap<String, Vec<String>>),
    Many,
}

impl<'a, U: PanelUser> Rows<'a, U> {
    pub(super) async fn new(
        state: &'a State,
        visit: &'a Visit<U>,
        ready: &'a Ready<'a>,
        request: &'a Request,
    ) -> laravel::Result<Self> {
        let names = reader(state, visit).names();
        let (decimal, dates) = ready.waiting.guess(&ready.fields, &ready.sheet);
        let import = ready.resource.import();
        let adds = import.is_none_or(|import| import.adds);
        let unique = ready.resource.unique_columns().await?;
        let mut rows = Self {
            state,
            visit,
            ready,
            request,
            check: match adds {
                true => Some(ready.resource.form_check(request, None, names).await?),
                false => None,
            },
            labels: ready.resource.field_labels(&reader(state, visit).names()),
            waits: ready.resource.waits(request, false)?,
            decimal: ready.waiting.decimal.or(known(decimal)),
            dates: ready.waiting.dates.or(known(dates)),
            unique,
            first: Vec::new(),
            related: HashMap::new(),
        };
        let by = import.and_then(|import| import.by).map(|by| by.name);
        let once = |field: &&FieldView| rows.unique.contains(&field.name) || by == Some(field.name);
        for field in ready.fields.iter().filter(once).collect::<Vec<_>>() {
            let mut first = HashMap::new();
            for (at, row) in ready.sheet.rows.iter().enumerate() {
                if let Some(Ok(value)) = rows.cell(field, row).map(|cell| rows.read(field, cell))
                    && !value.is_empty()
                {
                    first.entry(value).or_insert(at);
                }
            }
            rows.first.push((field.name, first));
        }
        Ok(rows)
    }

    fn text(&self, key: &str, values: &[(&str, String)]) -> String {
        self.state.0.i18n.get(&self.visit.lang, key, values)
    }

    fn cell<'r>(&self, field: &FieldView, row: &'r Row) -> Option<&'r str> {
        let at = *self.ready.waiting.columns.get(field.name)?;
        Some(row.cells.get(at).map_or("", String::as_str))
    }

    /// `cell` as the box of `field` sends it, or why it can't be read.
    fn read(&self, field: &FieldView, cell: &str) -> Result<String, String> {
        let wrong = |key: &str| self.text(key, &[("value", cell.to_owned())]);
        if field.control == "checkbox" {
            let words = (self.text("Yes", &[]), self.text("No", &[]));
            let yes = cell::yes_or_no(cell, (&words.0, &words.1));
            return yes
                .map(|yes| if yes { "1" } else { "0" }.to_owned())
                .ok_or_else(|| wrong("“:value” is neither yes nor no."));
        }
        if cell.is_empty() {
            return Ok(String::new());
        }
        if import::is_number(field) {
            let currency = field.money.as_ref().map(|money| money.currency.code());
            let number = cell::number(cell, self.decimal, currency).ok_or_else(|| wrong("“:value” isn't a number."))?;
            // Three digits after the point would be read as thousands where a comma is the decimal
            // mark: such an amount is no amount, unless its currency has as many.
            let thousandths = number.split_once('.').is_some_and(|(_, fraction)| fraction.len() == 3);
            let odd = currency.is_some_and(|code| Formats::new("en").currency_digits(code) != 3);
            return Ok(if thousandths && odd {
                format!("{number}0")
            } else {
                number
            });
        }
        match field.control {
            "date" => cell::date(cell, self.dates).ok_or_else(|| wrong("“:value” isn't a date.")),
            "datetime-local" => {
                cell::moment(cell, self.dates).ok_or_else(|| wrong("“:value” isn't a date with a time."))
            }
            "time" => cell::time(cell).ok_or_else(|| wrong("“:value” isn't a time.")),
            // Its options wait for another field's value: the form's own check says whether it fits.
            _ if field.picker.is_none() && !field.options.is_empty() && field.waits.is_none() => {
                self.option(field, cell)
            }
            _ => Ok(cell::text(cell).to_owned()),
        }
    }

    /// The value of a select's option, by its value or its label.
    fn option(&self, field: &FieldView, cell: &str) -> Result<String, String> {
        let label = cell.to_lowercase();
        let by_value = field.options.iter().find(|option| option.value == cell);
        let found = by_value.or_else(|| field.options.iter().find(|option| option.label.to_lowercase() == label));
        found.map(|option| option.value.clone()).ok_or_else(|| {
            let offered = field.options.iter().filter(|option| !option.value.is_empty());
            let mut labels: Vec<&str> = offered.map(|option| option.label.as_str()).collect();
            if labels.len() > NAMED {
                labels.truncate(NAMED);
                labels.push("…");
            }
            let values = [("value", cell.to_owned()), ("options", labels.join(", "))];
            self.text("“:value” isn't one of these: :options.", &values)
        })
    }

    /// The value of the record `cell` names in `field`, by its title; `typed` is what the row has in
    /// the fields before it, and `key` the record it changes.
    async fn record(
        &mut self,
        field: &'static str,
        cell: &str,
        typed: &serde_json::Map<String, Value>,
        key: Option<&str>,
    ) -> laravel::Result<Result<String, String>> {
        let given = if self.waits.iter().any(|wait| wait.field == field) {
            let reader = reader(self.state, self.visit);
            given_to(self.ready.resource, field, self.request, typed, key, reader).await?
        } else {
            None
        };
        let picker = self
            .ready
            .resource
            .picker(self.request, field, self.state.0.pickers, given.as_deref())?;
        let related = picker.as_ref().and_then(|picker| {
            let related = picker.resource(&self.state.0.resources)?;
            let seen = self.visit.resources.iter().any(|slug| *slug == related.info().slug);
            seen.then_some((picker, related))
        });
        let title = cell.to_lowercase();
        let found = match related {
            None => Vec::new(),
            Some((picker, related)) => {
                let place = (field, given);
                if !self.related.contains_key(&place) {
                    let all = related.offered_up_to(self.request, picker, MOST_RELATED).await?;
                    let known = match all {
                        None => Related::Many,
                        Some(records) => {
                            let mut titles: HashMap<String, Vec<String>> = HashMap::new();
                            for record in records {
                                titles
                                    .entry(record.title.trim().to_lowercase())
                                    .or_default()
                                    .push(record.key);
                            }
                            Related::All(titles)
                        }
                    };
                    self.related.insert(place.clone(), known);
                }
                match self.related.get(&place) {
                    Some(Related::All(titles)) => titles.get(&title).cloned().unwrap_or_default(),
                    _ => {
                        let asked = Pick {
                            owner: picker.owner.map(|owner| owner.name),
                            search: cell,
                            page: 1,
                            narrowing: picker.narrowing.as_ref(),
                            title: picker.title.as_ref(),
                            editable: false,
                            names: reader(self.state, self.visit).names(),
                        };
                        let picked = related.pick(self.request, asked).await?;
                        let named = picked.records.into_iter();
                        named
                            .filter(|record| record.title.trim().to_lowercase() == title)
                            .map(|record| record.key)
                            .collect()
                    }
                }
            }
        };
        let value = [("value", cell.to_owned())];
        Ok(match found.as_slice() {
            [one] => Ok(one.clone()),
            [] => Err(self.text("No record is called “:value”.", &value)),
            _ => Err(self.text("Several records are called “:value”.", &value)),
        })
    }

    /// What the form would send for `row`, and what is wrong with its values already. For a row that
    /// changes the record `key`, only what the file has a column for.
    async fn input(
        &mut self,
        at: usize,
        row: &Row,
        key: Option<&str>,
    ) -> laravel::Result<(serde_json::Map<String, Value>, InvalidInput)> {
        let mut input = serde_json::Map::new();
        let mut wrong = InvalidInput::new();
        let ready = self.ready;
        // A field that waits for another is read after it.
        let waits = |field: &&FieldView| self.waits.iter().any(|wait| wait.field == field.name);
        let (after, before): (Vec<&FieldView>, Vec<&FieldView>) = ready.fields.iter().partition(waits);
        for field in before.into_iter().chain(after) {
            let read = match self.cell(field, row) {
                None if key.is_some() => continue,
                // Not in the file: as the form starts, where a box not ticked says no.
                None if field.control == "checkbox" && field.value.is_empty() => Ok("0".to_owned()),
                None => Ok(field.value.clone()),
                Some(cell) if field.picker.is_some() && !cell.is_empty() => {
                    self.record(field.name, cell, &input, key).await?
                }
                Some(cell) => self.read(field, cell),
            };
            let read = read.and_then(|value| match self.first_with(field.name, &value) {
                Some(first) if first < at => {
                    let line = [("line", self.ready.sheet.rows[first].line.to_string())];
                    Err(self.text("The same value is on line :line.", &line))
                }
                _ => Ok(value),
            });
            let value = read.unwrap_or_else(|message| {
                wrong.add(field.name, message);
                String::new()
            });
            // The framework makes null of what a form sends empty.
            let value = if value.is_empty() {
                Value::Null
            } else {
                Value::from(value)
            };
            input.insert(field.name.to_owned(), value);
        }
        Ok((input, wrong))
    }

    fn first_with(&self, field: &str, value: &str) -> Option<usize> {
        let (_, first) = self.first.iter().find(|(name, _)| *name == field)?;
        first.get(value).copied()
    }

    /// The record `row` changes, when it is matched and there is one; else why it can't be told.
    async fn matched(&self, row: &Row) -> laravel::Result<Result<Option<String>, InvalidInput>> {
        let resource = self.ready.resource;
        let Some(import) = resource.import() else {
            return Ok(Ok(None));
        };
        let Some((by, field)) = import.by.and_then(|by| {
            let field = self.ready.fields.iter().find(|field| field.name == by.name)?;
            Some((by, field))
        }) else {
            return Ok(Ok(None));
        };
        let wrong = |message: String| Ok(Err(InvalidInput::new().with(by.name, message)));
        // What can't be read is said with the rest of the row.
        let value = self.cell(field, row).and_then(|cell| self.read(field, cell).ok());
        let value = value.unwrap_or_default();
        let named = [("value", value.clone())];
        let mut keys = match value.is_empty() {
            true => Vec::new(),
            false => resource.keys_with(self.request, by, &value).await?,
        };
        match keys.len() {
            0 if import.adds => Ok(Ok(None)),
            0 if value.is_empty() => wrong(self.text("Nothing says which record this row is.", &[])),
            0 => wrong(self.text("No record has “:value” here.", &named)),
            1 => Ok(Ok(keys.pop())),
            _ => wrong(self.text("Several records have “:value” here.", &named)),
        }
    }

    /// The request `row` makes: that of a form for a new record, or for the one it is matched with.
    async fn prepare(&mut self, parts: &Parts, at: usize, row: &Row) -> laravel::Result<Prepared> {
        match self.matched(row).await? {
            Ok(None) => self.prepare_new(parts, at, row).await,
            Ok(Some(key)) => self.prepare_change(parts, at, row, key).await,
            Err(wrong) => Ok(Prepared::refused(
                row_request(parts, serde_json::Map::new()).await?,
                wrong,
            )),
        }
    }

    /// The request that changes the record `key` as `row` says.
    async fn prepare_change(&mut self, parts: &Parts, at: usize, row: &Row, key: String) -> laravel::Result<Prepared> {
        let (state, visit, resource) = (self.state, self.visit, self.ready.resource);
        let by = resource.import().and_then(|import| import.by).map(|by| by.name);
        let (input, wrong) = self.input(at, row, Some(&key)).await?;
        let mut request = row_request(parts, serde_json::Map::new()).await?;
        let mut left_out = resource.withheld_fields(&request)?;
        left_out.extend(resource.unsent_fields(&request, true)?);
        // A password isn't emptied, and the value the record was found by is its own.
        let empty_passwords = resource.password_fields().into_iter();
        left_out.extend(empty_passwords.filter(|name| input.get(*name).is_none_or(Value::is_null)));
        let fields = self.ready.fields.iter().map(|field| field.name);
        let changes: Vec<(&'static str, Value)> = fields
            .filter(|name| Some(*name) != by && !left_out.contains(name))
            .filter(|name| !wrong.errors().contains_key(*name))
            .filter_map(|name| Some((name, input.get(name)?.clone())))
            .collect();
        let laid = lay_change(
            state,
            visit,
            &mut request,
            resource,
            &key,
            &changes,
            (true, &self.unique),
        )
        .await;
        let (hidden, refused) = match laid {
            Ok(Laid::Ready(hidden, refused)) => (hidden, refused),
            Ok(Laid::Missing) => {
                let gone = self.text("This record is gone.", &[]);
                return Ok(Prepared::refused(request, InvalidInput::new().with(KEY, gone)));
            }
            Err(error) if error.status() == StatusCode::FORBIDDEN => {
                let refused = self.text("You may not change this record.", &[]);
                return Ok(Prepared::refused(request, InvalidInput::new().with(KEY, refused)));
            }
            Err(error) => return Err(error),
        };
        let columns = changes.into_iter().map(|(name, _)| name);
        let columns = columns.filter(|name| !hidden.contains(name)).collect();
        Ok(Prepared {
            request,
            wrong: crate::form::with_kinds(Some(wrong), refused),
            hidden,
            change: Some((key, columns)),
        })
    }

    /// The request of a form for a new record, readied as [`send_new`](super::save::send_new) does.
    async fn prepare_new(&mut self, parts: &Parts, at: usize, row: &Row) -> laravel::Result<Prepared> {
        let (input, wrong) = self.input(at, row, None).await?;
        let (state, visit, resource) = (self.state, self.visit, self.ready.resource);
        let reader = reader(state, visit);
        let mut request = row_request(parts, input).await?;
        let withheld = resource.withheld_fields(&request)?;
        without_unsent(&mut request, withheld);
        with_whole_morphs(&mut request, resource, None).await?;
        let asked = resource.conditions(&request, false)?;
        let conditions = Conditions::sent(&mut request, asked).await?;
        let typed = as_the_input_struct_reads_it(&mut request, &resource_shapes(resource), (state, &visit.lang));
        let unsent = resource.unsent_fields(&request, false)?;
        without_unsent(&mut request, unsent);
        let empty = resource.stand_ins(&request, None, visit.seen(state)).await?;
        put_stand_ins(&mut request, empty);
        let form = FormSent::New { copy: None };
        let hidden = conditions.hide(&mut request, &typed, resource, form, reader).await?;
        let picks = sent_picks(resource, &mut request).await?;
        let refused = refused_picks(state, visit, resource, &request, &picks, (form, &hidden)).await?;
        let refused = crate::form::with_kinds(typed.refused(), refused);
        Ok(Prepared {
            request,
            hidden,
            wrong: crate::form::with_kinds(Some(wrong), Some(refused)),
            change: None,
        })
    }

    /// Whether `row` changes a record there is, and everything wrong with it, each with its field's
    /// label.
    async fn problems(
        &mut self,
        parts: &Parts,
        at: usize,
        row: &Row,
    ) -> laravel::Result<(bool, Vec<(String, String)>)> {
        let ready = self.prepare(parts, at, row).await?;
        let read = match (&ready.change, &self.check) {
            (Some((key, _)), _) => {
                let names = reader(self.state, self.visit).names();
                let resource = self.ready.resource;
                let check = resource.form_check(&ready.request, Some(key), names).await?;
                check.whole(ready.request).await?
            }
            (None, Some(check)) => check.whole(ready.request).await?,
            (None, None) => None,
        };
        let changes = ready.change.is_some();
        let errors = crate::form::with_kinds(Some(ready.wrong), read);
        Ok((changes, self.said(errors, &ready.hidden)))
    }

    /// Saves `row` as a form would, or says what is wrong with it.
    pub(super) async fn write(
        &mut self,
        parts: &Parts,
        at: usize,
        row: &Row,
    ) -> laravel::Result<Vec<(String, String)>> {
        let ready = self.prepare(parts, at, row).await?;
        if !ready.wrong.is_empty() {
            return Ok(self.said(ready.wrong, &ready.hidden));
        }
        let seen = self.visit.seen(self.state);
        let hidden = ready.hidden.clone();
        let resource = self.ready.resource;
        let saved = match &ready.change {
            Some((_, columns)) if columns.is_empty() => return Ok(Vec::new()),
            Some((key, columns)) => {
                let removed = crate::resource::Removed {
                    hidden,
                    ..Default::default()
                };
                resource
                    .update(&ready.request, key, removed, None, seen, columns)
                    .await?
            }
            None => {
                let new = (hidden, Default::default());
                resource.store(&ready.request, new, None, seen, None).await?
            }
        };
        Ok(match saved {
            Saved::Invalid(errors) => self.said(errors, &ready.hidden),
            Saved::Missing => vec![(String::new(), self.text("This record is gone.", &[]))],
            Saved::Done(..) | Saved::Outside(_) => Vec::new(),
        })
    }

    /// `errors` as the page says them, each with its field's label.
    fn said(&self, errors: InvalidInput, hidden: &[&'static str]) -> Vec<(String, String)> {
        let (state, visit) = (self.state, self.visit);
        let errors = crate::i18n::relabel(errors, &self.labels, &state.0.i18n, &visit.lang);
        let label = |name: &str| {
            let field = self.ready.fields.iter().find(|field| field.name == name);
            field.map(|field| field.label.clone()).unwrap_or_default()
        };
        // What a hidden field has isn't sent, so nothing is wrong with it.
        let shown = errors
            .errors()
            .iter()
            .filter(|(name, _)| !hidden.contains(&name.as_str()));
        shown
            .flat_map(|(name, messages)| messages.iter().map(|message| (label(name), message.clone())))
            .collect()
    }
}

/// What is wrong with a row as a whole is said under.
const KEY: &str = "_row";

/// A request of the panel's own that sends `input`, made from the parts of the one that asked.
async fn row_request(parts: &Parts, input: serde_json::Map<String, Value>) -> laravel::Result<Request> {
    let mut parts = parts.clone();
    let json = HeaderValue::from_static("application/json");
    parts.headers.insert("accept", json.clone());
    parts.headers.insert("content-type", json);
    parts.headers.remove("content-length");
    let body = Body::from(serde_json::to_vec(&input)?);
    let (_, mut request) = split(RawRequest::from_parts(parts, body)).await?;
    // Where a middleware has read the page's own form, the parts carry that and not the body.
    request.transform_input(move |sent| *sent = input.clone());
    Ok(request)
}

fn known<T>(guess: Guess<T>) -> Option<T> {
    match guess {
        Guess::Known(known) => Some(known),
        Guess::Unneeded | Guess::Unclear => None,
    }
}

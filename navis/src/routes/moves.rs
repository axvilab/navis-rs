//! Attach and detach in a has-many's related list. Each record has one parent, which a column of
//! its own names, so attaching and detaching save the record as its own form would be, sent with
//! that one change: see [`save_change`].

use super::*;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::resource::{Moves, OfLine, Record};

/// How many of the records leaving another parent the question names.
const NAMED: usize = 5;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Move {
    Attach,
    Detach,
}

impl Move {
    /// What is said when nothing was done.
    const fn nothing(self) -> &'static str {
        match self {
            Self::Attach => "Nothing was attached.",
            Self::Detach => "Nothing was detached.",
        }
    }
}

/// What a has-many's list is asked to do.
pub(super) struct Asked {
    pub(super) to: Move,
    /// The records, each named once.
    pub(super) keys: Vec<String>,
    /// The question that was answered, as [`Question::answer`] names it.
    pub(super) confirmed: Option<String>,
    /// Where the list is.
    pub(super) back: String,
}

/// Why nothing was attached or detached.
enum Stopped {
    /// Records would leave other parents, which wasn't asked yet.
    Asks(Question),
    /// What to tell the user.
    Refused(Notice),
}

/// What is asked before records leave the parents they have.
struct Question {
    text: String,
    /// Where they are now: "It leaves Casey's Boats."
    explain: String,
    /// What answering yes sends back: the records and the parents it named. Asked again when a
    /// record has moved to another since.
    answer: String,
}

/// Attaches the records asked for to the list's record, or detaches them, all or none in one
/// transaction. Each is locked first, must then be one the list offers the user for that, and one
/// the user may update; it is saved through its resource's input struct and `update`, and only the
/// column that ties it to its parent is written.
pub(super) async fn move_records<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &mut Request,
    (linked, moves): (&LinkedList<'_>, &Moves),
    asked: Asked,
) -> laravel::Result<Response> {
    // An `update` that takes the list's record gets it.
    request.extensions_mut().insert(linked.found.clone());
    let mut stopped = None;
    let saved = laravel::db::transaction(async |_| {
        stopped = move_all(state, visit, request, (linked, moves), &asked).await?;
        match stopped {
            None => Ok(()),
            // What was saved before it goes back too.
            Some(_) => Err(laravel::Error::msg("Navis: a related list moved no records")),
        }
    })
    .await;
    match stopped {
        Some(Stopped::Asks(question)) => question_view(state, visit, request, (linked, asked), question),
        Some(Stopped::Refused(notice)) => back_to_the_list(state, request, notice, asked).await,
        None => {
            saved?;
            let text = match asked.to {
                Move::Attach => "Attached",
                Move::Detach => "Detached",
            };
            let notice = Notice::new(Color::Success, state.0.i18n.get(&visit.lang, text, &[]));
            back_to_the_list(state, request, notice, asked).await
        }
    }
}

/// Goes back to the list with `notice`. Answering the question brings back the list alone, as
/// attaching without one does, so the dialog it was asked in closes by itself and the form under it
/// keeps what is typed.
async fn back_to_the_list(state: &State, request: &Request, notice: Notice, asked: Asked) -> laravel::Result<Response> {
    let answered = asked.confirmed.is_some() && asking_list(request).is_some();
    let response = back_with(&state.0, request, vec![notice], asked.back).await?;
    if !answered {
        return Ok(response);
    }
    let sent = response.headers().get("hx-trigger");
    let mut trigger: Value = sent
        .and_then(|sent| serde_json::from_slice(sent.as_bytes()).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    trigger["navis:close-modal"] = serde_json::json!({ "id": "nv-action-dialog" });
    Ok(response.with_header("hx-trigger", header_json(&trigger)))
}

/// The related list under a record's form that the script sent the request from.
fn asking_list(request: &Request) -> Option<&str> {
    request.header("navis-list").filter(|list| is_related_list(list))
}

/// Moves the records, inside the transaction; what stops it, when something does.
async fn move_all<U>(
    state: &State,
    visit: &Visit<U>,
    request: &mut Request,
    (linked, moves): (&LinkedList<'_>, &Moves),
    asked: &Asked,
) -> laravel::Result<Option<Stopped>> {
    let child = linked.child.as_ref();
    let text = |key: &str| state.0.i18n.get(&visit.lang, key, &[]);
    let refused = |title: &str| Ok(Some(Stopped::Refused(Notice::new(Color::Warning, text(title)))));
    let because = |record: &Record, reason: String| {
        let mut notice = Notice::new(Color::Warning, text(asked.to.nothing()));
        notice.body = Some(format!("{}: {reason}", child.line_title(record)));
        notice
    };
    let not_offered = match asked.to {
        Move::Attach => "Nothing was attached: choose among the records offered.",
        Move::Detach => "Nothing was detached: choose among the list's records.",
    };
    let picker = linked.picker(asked.to == Move::Detach);
    let records = child.picked_lines(request, &picker, &asked.keys, true).await?;
    if records.len() != asked.keys.len() {
        return refused(not_offered);
    }
    for record in &records {
        let answer = child.may_of_line(request, OfLine::Update(record)).await?;
        if !answer.allowed() {
            let reason = why(state, &visit.lang, &answer).unwrap_or_else(|| text("You may not do this"));
            return Ok(Some(Stopped::Refused(because(record, reason))));
        }
    }
    if asked.to == Move::Attach
        && let Some(question) = leaving(state, visit, request, (linked, moves), &records).await?
        && asked.confirmed.as_ref() != Some(&question.answer)
    {
        return Ok(Some(Stopped::Asks(question)));
    }

    let change: Vec<(&'static str, Value)> = moves
        .tie
        .values()
        .map(|(column, value)| match asked.to {
            Move::Attach => (column, Value::from(value)),
            Move::Detach => (column, Value::Null),
        })
        .collect();
    let unique = child.unique_columns().await?;
    // Each record is saved from what its own form holds, with nothing left of the one before.
    let untouched = request.extensions_mut().clone();
    let mut keys = Vec::with_capacity(records.len());
    for record in &records {
        let key = child.line_key(record);
        *request.extensions_mut() = untouched.clone();
        let saved = save_change(state, visit, request, child, &key, &change, Some(&unique)).await?;
        match saved {
            Some(Saved::Done(..)) => {}
            Some(Saved::Invalid(errors)) => {
                // Each error by its field's label: the list shows no such field.
                let wrong = Wrong::of(state, visit, (child, request), "", errors)?;
                let said = wrong.others.and_then(|others| others.body);
                let mut notice = because(record, said.unwrap_or_default());
                if wrong.in_form {
                    let mut query = form_urlencoded::Serializer::new(String::new());
                    query.append_pair("back", &asked.back);
                    let form = format!("{}?{}", edit_url(state, &child.info().slug, &key), query.finish());
                    notice.link = Some((text("Open the form"), form));
                }
                return Ok(Some(Stopped::Refused(notice)));
            }
            None => {
                let hidden = text("Its form hides the field that would change.");
                return Ok(Some(Stopped::Refused(because(record, hidden))));
            }
            Some(Saved::Missing | Saved::Outside(_)) => return refused(not_offered),
        }
        keys.push(key);
    }
    *request.extensions_mut() = untouched;
    // A list of only some of the record's records, such as the open ones, may not take it.
    if asked.to == Move::Attach {
        let others = child.picked_lines(request, &linked.picker(true), &keys, false).await?;
        if others.len() != keys.len() {
            return refused("This list can't add records that way.");
        }
    }
    Ok(None)
}

/// What to ask before `records` are attached: which of them leave another parent, and which one;
/// `None` when none does. A parent the user doesn't see isn't named.
async fn leaving<U>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    (linked, moves): (&LinkedList<'_>, &Moves),
    records: &[Record],
) -> laravel::Result<Option<Question>> {
    let (child, parent) = (linked.child.as_ref(), linked.parent.as_ref());
    // The parent each record has: by a morph-to its kind too, as two kinds may share a key.
    let mut held: Vec<(&Record, (Option<String>, String))> = Vec::new();
    for record in records {
        let value = child.line_value(record, moves.tie.foreign_key);
        let kind = moves.tie.kind.map(|(column, _)| child.line_value(record, column));
        let same = value == moves.tie.value && kind.as_deref() == moves.tie.kind.map(|(_, kind)| kind);
        if !value.is_empty() && !same {
            held.push((record, (kind, value)));
        }
    }
    if held.is_empty() {
        return Ok(None);
    }
    let mut values: BTreeMap<Option<String>, BTreeSet<String>> = BTreeMap::new();
    for (_, (kind, value)) in &held {
        values.entry(kind.clone()).or_default().insert(value.clone());
    }
    let mut parents: HashMap<(Option<String>, String), String> = HashMap::new();
    for (kind, values) in values {
        let of_kind = match &kind {
            None => Some(parent),
            Some(kind) => visit.seen(state).of_morph(kind),
        };
        let Some(resource) = of_kind else {
            continue;
        };
        let label = kind.as_ref().map(|_| resource.info().label(&state.0.i18n, &visit.lang));
        let values: Vec<String> = values.into_iter().collect();
        for found in resource.picked_records(request, moves.owner, &values).await? {
            let title = match &label {
                Some(label) => format!("{label} · {}", found.title),
                None => found.title,
            };
            parents.insert((kind.clone(), found.key), title);
        }
    }
    let text = |key: &str, args: &[(&str, String)]| state.0.i18n.get(&visit.lang, key, args);
    let alone = records.len() == 1;
    let said: Vec<String> = held
        .iter()
        .map(|(record, held)| {
            let record = ("record", child.line_title(record));
            match parents.get(held) {
                Some(title) if alone => text("It leaves :title.", &[("title", title.clone())]),
                Some(title) => text(":record leaves :title.", &[record, ("title", title.clone())]),
                None if alone => text("It leaves a record you don't see.", &[]),
                None => text(":record leaves a record you don't see.", &[record]),
            }
        })
        .collect();
    let mut explain = said.iter().take(NAMED).cloned().collect::<Vec<_>>().join(" ");
    if said.len() > NAMED {
        let more = i64::try_from(said.len() - NAMED).unwrap_or(i64::MAX);
        explain.push(' ');
        explain.push_str(&state.0.i18n.choice(
            &visit.lang,
            "One more leaves another record.|:count more leave other records.",
            more,
            &[],
        ));
    }
    let mut named = <sha1::Sha1 as sha1::Digest>::new();
    for ((record, _), said) in held.iter().zip(&said) {
        sha1::Digest::update(&mut named, format!("{}\n{said}\n", child.line_key(record)));
    }
    let question = match records {
        [record] => text("Attach :title to this record?", &[("title", child.line_title(record))]),
        _ => text("Attach the selected records to this record?", &[]),
    };
    Ok(Some(Question {
        text: question,
        explain,
        answer: hex::encode(sha1::Digest::finalize(named)),
    }))
}

/// The question, over the page the script sent it from, or on a page of its own.
fn question_view<U: PanelUser>(
    state: &State,
    visit: &Visit<U>,
    request: &Request,
    (linked, asked): (&LinkedList<'_>, Asked),
    question: Question,
) -> laravel::Result<Response> {
    let i18n = &state.0.i18n;
    let label = i18n.get(&visit.lang, "Attach", &[]);
    let dialog = request.header("hx-request") == Some("true");
    let mut data = if dialog {
        serde_json::json!({ "lang": visit.lang, "title": label })
    } else {
        let info = linked.parent.info();
        let current = format!("/{}", info.slug);
        let page = Page {
            title: label.clone(),
            current: &current,
        };
        let mut data = shell::context(&state.0, &visit.visitor(), &page);
        let title = linked.title.clone();
        data["breadcrumbs"] = serde_json::json!([
            { "label": info.plural(i18n, &visit.lang), "url": state.0.url(&current) },
            { "label": title, "url": asked.back },
            { "label": label, "url": null },
        ]);
        data["back"] = serde_json::json!({ "label": title, "url": asked.back });
        data
    };
    let names = crate::i18n::Names {
        i18n,
        lang: &visit.lang,
    };
    window_shown(&mut data, crate::Window::default().view(&names, 1, &[]), dialog);
    data["action"] = Value::from(request.path());
    data["question"] = Value::from(question.text);
    data["explain"] = Value::from(question.explain);
    data["subject"] = Value::Null;
    data["confirmed"] = Value::from(question.answer);
    data["records"] = serde_json::to_value(&asked.keys)?;
    data["form_blocks"] = Value::Array(Vec::new());
    data["color"] = Value::from(Color::Neutral.as_str());
    data["back_url"] = Value::from(asked.back);
    data["list_id"] = Value::from(asking_list(request));
    data["in_dialog"] = Value::from(dialog);
    data["drawer"] = Value::from(false);
    data["click_away"] = Value::from(state.0.close_on_click_away);
    data["warn_unsaved"] = Value::from(false);
    let template = match dialog {
        true => "navis::resources.action-dialog",
        false => "navis::resources.action",
    };
    Ok(view(template, data).into_response())
}

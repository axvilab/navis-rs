//! Fields that wait for another: what the other holds, checked before it reaches the
//! application's closure, and what the form offers for it.

use super::*;
use crate::form::{From, Wait, WaitView};

/// What the fields others wait for hold, by name, each as its input struct reads it. One that is
/// empty, or holds what the user may not choose there, is left out.
pub(crate) type Given = HashMap<&'static str, String>;

/// A form of a resource that picks records: the resource, and the record's key when it edits one.
pub(crate) type PickingForm<'a> = (&'a dyn AnyResource, Option<&'a str>);

/// What the fields of `waits` are given, from what the form holds, `held`. A value the form sends
/// must be one its own field offers before another field's closure sees it: a closure never
/// answers about a record the user may not pick. `form` is the resource's form; an action's picks
/// no records.
pub(crate) async fn given(
    waits: &[Wait],
    held: &HashMap<&'static str, String>,
    form: Option<PickingForm<'_>>,
    request: &Request,
    reader: Reader<'_>,
) -> laravel::Result<Given> {
    let mut given = Given::new();
    for wait in waits {
        let other = wait.other;
        let Some(value) = held.get(other).filter(|value| !value.is_empty()) else {
            continue;
        };
        if given.contains_key(other) {
            continue;
        }
        // The other may wait itself, for a field before it, whose value is checked by now.
        let before = waits.iter().find(|wait| wait.field == other);
        // What a morph-to's record is: a kind the user sees, or the record's own.
        let kind = waits
            .iter()
            .find(|wait| wait.other == other)
            .and_then(|wait| wait.is_kind(value));
        let for_other = before.and_then(|wait| given.get(wait.other)).map(String::as_str);
        let offered = if wait.from != From::Sent {
            // The record's own.
            true
        } else if let Some(known) = kind {
            let seen = reader.seen().of_morph(value).is_some();
            known && (seen || own_value(form, other, request).await?.as_ref() == Some(value))
        } else if let Some(values) = before.and_then(|wait| wait.values(for_other)) {
            values.contains(value)
        } else if let Some((resource, key)) = form
            && let Some(picker) = resource.picker(request, other, reader.panel.pickers, for_other)?
        {
            let before = before.map(|wait| (wait.other, for_other));
            may_pick((resource, key), other, &picker, before, value, request, reader).await?
        } else {
            true
        };
        if offered {
            given.insert(other, value.clone());
        }
    }
    Ok(given)
}

/// Whether the user may pick `value` in the form's field `field`: the picker offers it, or, where
/// the user doesn't see the related records, it is the record's own. When the field waits for
/// `other`, the record's own stays only while the other holds what the record has, or fits what
/// it holds now.
pub(crate) async fn may_pick(
    (resource, key): PickingForm<'_>,
    field: &str,
    picker: &form::Picker,
    other: Option<(&'static str, Option<&str>)>,
    value: &str,
    request: &Request,
    reader: Reader<'_>,
) -> laravel::Result<bool> {
    // The record's own stays, seen or not; any other is one its kind's picker offers.
    if picker.is_morph() {
        let form = Some((resource, key));
        let Some((kind_field, Some(kind))) = other else {
            return Ok(false);
        };
        let kept = own_value(form, field, request).await?.as_deref() == Some(value)
            && own_value(form, kind_field, request).await?.as_deref() == Some(kind);
        return match reader.seen().of_morph(kind) {
            _ if kept => Ok(true),
            Some(related) => related.offers(request, picker, value).await,
            None => Ok(false),
        };
    }
    let Some(related) = picker.resource(&reader.panel.resources) else {
        return Ok(true);
    };
    if reader.visible.contains(&related.info().slug) {
        return related.offers(request, picker, value).await;
    }
    let Some(key) = key else {
        return Ok(false);
    };
    if resource.stored(request, key, field).await?.as_deref() != Some(value) {
        return Ok(false);
    }
    match other {
        Some((other, given)) if resource.stored(request, key, other).await?.as_deref() != given => {
            related.offers(request, picker, value).await
        }
        _ => Ok(true),
    }
}

/// What the record the form edits holds in `field`; nothing for a new one.
async fn own_value(form: Option<PickingForm<'_>>, field: &str, request: &Request) -> laravel::Result<Option<String>> {
    match form {
        Some((resource, Some(key))) => resource.stored(request, key, field).await,
        _ => Ok(None),
    }
}

/// The fields of a form being drawn that wait for another, with what the others hold.
pub(super) struct Waiting {
    waits: Vec<Wait>,
    /// What each field others wait for holds, as its box sends it.
    held: HashMap<&'static str, String>,
    given: Given,
    labels: Vec<(std::borrow::Cow<'static, str>, crate::i18n::Label)>,
}

impl Waiting {
    /// What the fields of `form`, drawn as `sections` without those `withheld`, wait for: what was
    /// sent, else what the form starts with. A field hidden by its condition holds nothing.
    pub(super) async fn of<M: Model>(
        (form, withheld): (&FormSpec<M>, &WithheldFields),
        record: Option<&M>,
        sections: &[SectionView],
        picking: Option<PickingForm<'_>>,
        request: &Request,
        reader: Reader<'_>,
    ) -> laravel::Result<Self> {
        let editing = picking.is_some() && record.is_some();
        let waits = form.waits(editing, withheld);
        let mut waiting = Self {
            waits,
            held: HashMap::new(),
            given: Given::new(),
            labels: Vec::new(),
        };
        if waiting.waits.is_empty() {
            return Ok(waiting);
        }
        waiting.labels = form.labels(&reader.names());
        let holds = |name: &str, from: From| {
            match from {
                From::Absent => record.map(|record| value_of(record, Some(name))),
                From::Shown => None,
                From::Sent => reader
                    .tied
                    .and_then(|tie| tie.values().find(|(field, _)| *field == name))
                    .map(|(_, value)| value.to_owned())
                    .or_else(|| sent_for(name, request, reader)),
            }
            .or_else(|| {
                form::every_field(sections)
                    .find(|field| field.name == name)
                    .map(|field| field.value.clone())
            })
            .unwrap_or_default()
        };

        let conditions = form.conditions(editing, withheld);
        let values: HashMap<&str, String> = conditions
            .iter()
            .map(|condition| {
                let value = holds(condition.other, condition.from);
                (condition.other, condition.compared(&serde_json::Value::String(value)))
            })
            .collect();
        let hidden = form::hidden(&conditions, &values);
        let mut read = HashMap::new();
        for wait in &waiting.waits {
            if hidden.iter().any(|condition| condition.field == wait.other) {
                continue;
            }
            let typed = holds(wait.other, wait.from);
            if let Some(value) = wait.read(&typed, reader) {
                read.insert(wait.other, value);
            }
            waiting.held.insert(wait.other, typed);
        }
        waiting.given = given(&waiting.waits, &read, picking, request, reader).await?;
        Ok(waiting)
    }

    /// The field's wait, when it has one.
    fn of_field(&self, field: &str) -> Option<&Wait> {
        self.waits.iter().find(|wait| wait.field == field)
    }

    /// The other field the field waits for, with its value.
    pub(super) fn other(&self, field: &str) -> Option<(&'static str, Option<&str>)> {
        let wait = self.of_field(field)?;
        Some((wait.other, self.given.get(wait.other).map(String::as_str)))
    }

    /// `url`, a picker's address, with what the field waits for: the other field's value, and
    /// what the other waits for itself, so the address checks each again.
    pub(super) fn address(&self, field: &str, url: String) -> String {
        let mut query = form_urlencoded::Serializer::new(String::new());
        let mut next = self.of_field(field);
        while let Some(wait) = next {
            if wait.from == From::Sent {
                let held = self.held.get(wait.other).map_or("", String::as_str);
                query.append_pair(&format!("_for[{}]", wait.other), held);
            }
            next = self.of_field(wait.other);
        }
        let query = query.finish();
        match query.is_empty() {
            true => url,
            false if url.contains('?') => format!("{url}&{query}"),
            false => format!("{url}?{query}"),
        }
    }

    /// What the template draws of the field's wait; `lost` when what was sent for the field isn't
    /// among what it offers now.
    pub(super) fn view(&self, field: &str, lost: bool, reader: Reader<'_>) -> Option<WaitView> {
        let wait = self.of_field(field)?;
        let label = |name: &str| {
            self.labels
                .iter()
                .find(|(field, _)| *field == name)
                .map(|(_, label)| label.text.clone())
                .unwrap_or_default()
        };
        let text = |text: &str, name: &str, label: String| reader.i18n.get(reader.lang, text, &[(name, label)]);
        Some(WaitView {
            other: (wait.sent && wait.from == From::Sent).then_some(wait.other),
            given: self.held.get(wait.other).cloned().unwrap_or_default(),
            first: (!self.given.contains_key(wait.other))
                .then(|| text("Choose the :field first", "field", label(wait.other).to_lowercase())),
            cleared: lost.then(|| {
                text(
                    ":field: the earlier choice no longer fits and was cleared.",
                    "field",
                    label(field),
                )
            }),
        })
    }

    /// Each field that waits for another to choose one of an enum's values offers those for the
    /// other's value.
    pub(super) fn offer_values(&self, sections: &mut [SectionView], request: &Request, reader: Reader<'_>) {
        for field in sections.iter_mut().flat_map(|section| section.fields.iter_mut()) {
            let Some((_, given)) = self.other(field.name) else {
                continue;
            };
            let Some(values) = self.of_field(field.name).and_then(|wait| wait.values(given)) else {
                continue;
            };
            // In the closure's order; "None", an optional field's radio button, stays first.
            let place = |choice: &list::Choice| values.iter().position(|value| *value == choice.value);
            field
                .options
                .retain(|choice| choice.value.is_empty() || place(choice).is_some());
            field.options.sort_by_key(place);
            let sent = sent_for(field.name, request, reader).filter(|sent| !sent.is_empty());
            let lost = sent.is_some_and(|sent| !values.contains(&sent));
            field.waits = self.view(field.name, lost, reader);
        }
    }
}

/// What was sent for the field `name`, one value as text, empty for one sent empty: by the form
/// drawn again, else as the session keeps it; `None` when nothing was.
pub(super) fn sent_for(name: &str, request: &Request, reader: Reader<'_>) -> Option<String> {
    let sent = match reader.sent {
        Some(sent) => sent.get(name).cloned(),
        None => request
            .session()
            .ok()
            .and_then(|session| session.old::<serde_json::Value>(name)),
    };
    Some(match sent? {
        serde_json::Value::String(text) => text,
        serde_json::Value::Number(number) => number.to_string(),
        serde_json::Value::Bool(flag) => if flag { "1" } else { "0" }.to_owned(),
        _ => String::new(),
    })
}

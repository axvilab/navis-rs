//! A record that somebody else changed while its form was open. The form carries a mark of each value
//! it was drawn with, so a save can tell what its user changed from what others did: a field only
//! others changed keeps their value, and one that both changed is asked about.

use super::*;

/// A longer value of somebody else's isn't repeated in the message.
const LONGEST_SHOWN: usize = 80;

/// What the form sends for one field with nothing changed.
pub(crate) struct DrawnField {
    pub name: &'static str,
    /// Each box by its name, such as `lines[0][quantity]`, with what is in it.
    pub boxes: Vec<(String, String)>,
    /// A yes or no, whose box not ticked may send a `0` or nothing.
    pub is_flag: bool,
}

impl DrawnField {
    /// Its value among what a form sent.
    fn as_sent(&self) -> Value {
        if let [(name, text)] = self.boxes.as_slice()
            && name == self.name
        {
            return Value::from(text.as_str());
        }
        let mut rows: Vec<Value> = Vec::new();
        for (name, text) in &self.boxes {
            // `tags[]`, or `lines[0][quantity]`.
            let mut parts = name[self.name.len()..]
                .split(['[', ']'])
                .filter(|part| !part.is_empty());
            let (Some(at), Some(field)) = (parts.next().and_then(|at| at.parse::<usize>().ok()), parts.next()) else {
                rows.push(Value::from(text.as_str()));
                continue;
            };
            if rows.len() <= at {
                rows.resize(at + 1, Value::Object(serde_json::Map::new()));
            }
            rows[at][field] = Value::from(text.as_str());
        }
        Value::Array(rows)
    }
}

/// What the texts of a field say together. An empty box says nothing.
fn said<'a>(texts: impl Iterator<Item = &'a str>, is_flag: bool) -> String {
    let texts = texts.filter(|text| !text.is_empty() && !(is_flag && *text == "0"));
    texts
        .map(|text| text.replace("\r\n", "\n"))
        .collect::<Vec<_>>()
        .join("\0")
}

/// The texts of a value as the form sent it, in their order.
fn texts_of<'a>(value: &'a Value, into: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => into.push(text),
        Value::Array(values) => values.iter().for_each(|value| texts_of(value, into)),
        // Fields of a row come in the form's order, or not: by their names.
        Value::Object(fields) => {
            let mut fields: Vec<_> = fields.iter().collect();
            fields.sort_by_key(|(name, _)| *name);
            fields.into_iter().for_each(|(_, value)| texts_of(value, into));
        }
        _ => {}
    }
}

/// The mark of a field's value as the form sent it.
fn mark_of(value: &Value, is_flag: bool) -> String {
    let mut texts = Vec::new();
    texts_of(value, &mut texts);
    mark(&said(texts.into_iter(), is_flag))
}

/// FNV-1a: the same on every server and in every version of the application.
fn mark(says: &str) -> String {
    let hash = says.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:x}")
}

/// The marks of what a form is drawn with, by field: `name:9f2c…,stock:…`.
pub(crate) fn marks_of(fields: &[DrawnField]) -> String {
    let marks = fields
        .iter()
        .map(|field| format!("{}:{}", field.name, mark_of(&field.as_sent(), field.is_flag)));
    marks.collect::<Vec<_>>().join(",")
}

/// Puts what others changed since the form was drawn into `request`, where its user left the field
/// alone, and gives the fields that both changed, each to another value.
pub(super) async fn merge_changes<U: PanelUser>(
    (state, visit): (&State, &Visit<U>),
    resource: &dyn AnyResource,
    request: &mut Request,
    key: &str,
    marks: &str,
) -> laravel::Result<Vec<&'static str>> {
    let Some(fields) = resource.drawn_fields(request, key, reader(state, visit)).await? else {
        return Ok(Vec::new());
    };
    let input = sent_values(request).await?;
    let drawn: std::collections::HashMap<&str, &str> =
        marks.split(',').filter_map(|mark| mark.split_once(':')).collect();
    let (mut theirs, mut both) = (Vec::new(), Vec::new());
    for field in fields {
        let Some(drawn) = drawn.get(field.name) else {
            continue;
        };
        let value = field.as_sent();
        let now = mark_of(&value, field.is_flag);
        let sent = mark_of(input.get(field.name).unwrap_or(&Value::Null), field.is_flag);
        if now == *drawn || now == sent {
            continue;
        }
        if sent == *drawn {
            theirs.push((field.name.to_owned(), value));
        } else {
            both.push(field.name);
        }
    }
    if !theirs.is_empty() {
        request.transform_input(move |input| input.extend(theirs.clone()));
    }
    Ok(both)
}

/// What is said at each of the `fields` that somebody else changed too.
pub(super) async fn said_of_changes<U: PanelUser>(
    (state, visit): (&State, &Visit<U>),
    resource: &dyn AnyResource,
    request: &Request,
    key: &str,
    fields: &[&'static str],
) -> laravel::Result<InvalidInput> {
    let form = resource.edit_form(request, key, reader(state, visit)).await?;
    let drawn = |name: &str| {
        let mut all = form.iter().flat_map(|form| &form.sections);
        all.find_map(|section| section.fields.iter().find(|field| field.name == name))
    };
    let mut said = InvalidInput::new();
    for name in fields {
        let message = match drawn(name).and_then(shown) {
            Some(value) => state.0.i18n.get(
                &visit.lang,
                "Somebody changed this to “:value” while you were editing. Save again to keep yours.",
                &[("value", value)],
            ),
            None => state.0.i18n.get(
                &visit.lang,
                "Somebody changed this while you were editing. Save again to keep yours.",
                &[],
            ),
        };
        said.add(*name, message);
    }
    Ok(said)
}

/// The field's value as words of one line, when it has such.
fn shown(field: &form::FieldView) -> Option<String> {
    let value = match field.control {
        _ if field.picker.is_some() => return None,
        "select" | "radio" | "buttons" => field
            .options
            .iter()
            .find(|option| option.value == field.value)?
            .label
            .clone(),
        "text" | "email" | "url" | "tel" | "number" | "date" | "time" => field.value.clone(),
        _ => return None,
    };
    (!value.is_empty() && value.chars().count() <= LONGEST_SHOWN).then_some(value)
}

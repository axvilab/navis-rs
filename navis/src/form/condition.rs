//! Fields shown only while another field holds some value, `.visible_when(..)`, as the server
//! reads what was sent: the fields hidden then, whose values aren't taken.

use std::collections::HashMap;

use laravel::view::minijinja::value::Value;
use laravel::view::minijinja::{Error, ErrorKind, State};
use serde::Deserialize;

use super::*;

/// One field shown on a condition: while `other` holds one of `values`, as the form sends them.
#[derive(Clone, Debug)]
pub(crate) struct Condition {
    pub field: &'static str,
    /// The form sends the field; one it shows disabled takes part in other fields' chains only.
    pub sent: bool,
    pub other: &'static str,
    pub values: Vec<String>,
    /// The other field is a box to tick.
    pub flag: bool,
    /// Where the other field's value is read.
    pub from: From,
    /// How the field is sent with nothing in it: an empty list for a list its input struct can't
    /// do without, `None` to leave it out.
    pub empty: Option<serde_json::Value>,
}

/// Where the value of the field a condition is about comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum From {
    /// The form sends it.
    Sent,
    /// The form shows it disabled, so it holds what the form started with, whatever is sent.
    Shown,
    /// The form doesn't have it.
    Absent,
}

impl From {
    /// Where the value of `other` comes from in a form that hides and disables these fields.
    pub(super) fn of(other: &str, hidden: &[&str], disabled: &[&str]) -> Self {
        if hidden.contains(&other) {
            Self::Absent
        } else if disabled.contains(&other) {
            Self::Shown
        } else {
            Self::Sent
        }
    }
}

impl<M: Model> FormSpec<M> {
    /// The conditions of the fields that the form for a record, when `editing`, or for a new
    /// record, shows to a user the fields `withheld` are kept from.
    pub(crate) fn conditions(&self, editing: bool, withheld: &WithheldFields) -> Vec<Condition> {
        let (hidden, disabled) = (self.hidden_in(editing, withheld), self.disabled_in(editing));
        self.fields
            .iter()
            .filter(|spec| !hidden.contains(&spec.field.name))
            .filter_map(|spec| {
                let (other, values) = spec.when.as_ref()?;
                Some(Condition {
                    field: spec.field.name,
                    sent: !disabled.contains(&spec.field.name),
                    other,
                    values: values.clone(),
                    from: From::of(other, &hidden, &disabled),
                    flag: self
                        .spec_of(other)
                        .is_some_and(|spec| spec.field.kind == ValueShape::Boolean),
                    empty: empty_list(&spec.field),
                })
            })
            .collect()
    }
}

/// What a list, a map or a field of several files that can't be left out is read from when the
/// form sends nothing for it.
pub(super) fn empty_list(field: &Field) -> Option<serde_json::Value> {
    if field.may_be_left_out() {
        return None;
    }
    match &field.kind {
        ValueShape::List(_) => Some(serde_json::Value::Array(Vec::new())),
        ValueShape::Map(_) => Some(serde_json::Value::Object(serde_json::Map::new())),
        _ => None,
    }
}

impl Condition {
    /// What was sent for the other field, as the condition compares it: text as it is, a flag as
    /// its box sends it, however a client wrote it. Empty for a list, a map or nothing at all.
    pub(crate) fn compared(&self, sent: &serde_json::Value) -> String {
        compared(sent, self.flag)
    }
}

fn compared(sent: &serde_json::Value, flag: bool) -> String {
    let text = match sent {
        serde_json::Value::Bool(flag) => flag.to_string(),
        serde_json::Value::Number(number) => number.to_string(),
        serde_json::Value::String(text) => text.clone(),
        _ => String::new(),
    };
    match text.as_str() {
        "true" | "on" | "yes" if flag => "1".to_owned(),
        "false" | "off" | "no" if flag => "0".to_owned(),
        _ => text,
    }
}

/// The conditions whose field is hidden while the fields hold `values`.
pub(crate) fn hidden<'a>(conditions: &'a [Condition], values: &HashMap<&str, String>) -> Vec<&'a Condition> {
    let value = |condition: &Condition| values.get(condition.other).cloned().unwrap_or_default();
    conditions
        .iter()
        .filter(|condition| {
            !shown(
                chain(condition, conditions)
                    .into_iter()
                    .map(|link| (link.values.as_slice(), value(link))),
            )
        })
        .collect()
}

/// The conditions that decide whether the field of `condition` is shown, its own the last: the
/// field it waits for may wait for another, and so on. Two that wait for each other end.
pub(super) fn chain<'a>(condition: &'a Condition, all: &'a [Condition]) -> Vec<&'a Condition> {
    let mut links = vec![condition];
    let mut first = condition;
    while let Some(link) = all
        .iter()
        .find(|link| link.field == first.other && links.iter().all(|seen| seen.field != link.field))
    {
        links.push(link);
        first = link;
    }
    links.reverse();
    links
}

/// Whether the field at the end of a [`chain`] is shown: each link is the values that satisfy
/// it and what its field holds. A field that is hidden itself holds nothing for the next one.
/// The one rule of what a form shows: a save reads what was sent by it, and the form's template
/// draws by it, through [`draws`]; `navis.js` follows it as the user types.
fn shown<'a>(links: impl Iterator<Item = (&'a [String], String)>) -> bool {
    links.fold(true, |there, (wanted, value)| {
        let value = if there { value } else { String::new() };
        wanted.contains(&value)
    })
}

/// When a field is shown, as the form's template draws it: while `field` holds one of `values`,
/// for the script to follow, and the whole chain the first drawing is decided by.
#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct WhenView {
    pub field: String,
    pub values: Vec<String>,
    links: Vec<Link>,
}

/// One condition of a chain.
#[derive(Debug, Serialize, Deserialize)]
struct Link {
    field: String,
    values: Vec<String>,
    flag: bool,
    /// Whether the form sends its field, so what was sent wins over `current`.
    sent: bool,
    /// What the form starts its field with, for a form that hasn't been sent back.
    current: String,
}

impl WhenView {
    /// The view of `condition`, one of `all`, in a form whose fields start from `current`.
    pub(super) fn of(condition: &Condition, all: &[Condition], current: &HashMap<&str, String>) -> Self {
        let links = chain(condition, all).into_iter().map(|link| Link {
            field: link.other.to_owned(),
            values: link.values.clone(),
            flag: link.flag,
            sent: link.from == From::Sent,
            current: current.get(link.other).cloned().unwrap_or_default(),
        });
        Self {
            field: condition.other.to_owned(),
            values: condition.values.clone(),
            links: links.collect(),
        }
    }

    /// Whether the field shows with what the form starts with, as a record's page reads it.
    pub(crate) fn starts_shown(&self) -> bool {
        shown(
            self.links
                .iter()
                .map(|link| (link.values.as_slice(), link.current.clone())),
        )
    }
}

/// The template's `navis_field_shown(field.when, old)`: whether the form shows the field now,
/// by what was sent, which `old` gives, or else by what the form starts with. Without `old` the
/// form wasn't sent.
pub(crate) fn draws(state: &State<'_, '_>, when: &Value, old: Option<&Value>) -> Result<bool, Error> {
    let when: Option<WhenView> = serde_json::to_value(when)
        .and_then(serde_json::from_value)
        .map_err(|error| Error::new(ErrorKind::InvalidOperation, error.to_string()))?;
    let Some(when) = when else { return Ok(true) };
    let mut links = Vec::with_capacity(when.links.len());
    for link in &when.links {
        let value = match old.filter(|_| link.sent) {
            Some(old) => {
                let sent = old.call(state, &[Value::from(&link.field), Value::from(&link.current)])?;
                let sent = serde_json::to_value(&sent)
                    .map_err(|error| Error::new(ErrorKind::InvalidOperation, error.to_string()))?;
                compared(&sent, link.flag)
            }
            None => link.current.clone(),
        };
        links.push((link.values.as_slice(), value));
    }
    Ok(shown(links.into_iter()))
}

#[cfg(test)]
mod tests {
    use super::{Condition, From, hidden};
    use std::collections::HashMap;

    fn when(field: &'static str, other: &'static str, value: &str) -> Condition {
        Condition {
            field,
            sent: true,
            other,
            values: vec![value.to_owned()],
            flag: false,
            from: From::Sent,
            empty: None,
        }
    }

    fn names(conditions: &[Condition], values: &[(&'static str, &str)]) -> Vec<&'static str> {
        let values: HashMap<&str, String> = values
            .iter()
            .map(|(name, value)| (*name, (*value).to_owned()))
            .collect();
        hidden(conditions, &values)
            .iter()
            .map(|condition| condition.field)
            .collect()
    }

    #[test]
    fn a_field_is_hidden_until_the_other_holds_its_value() {
        let notes = [when("notes", "in_stock", "1")];
        assert_eq!(names(&notes, &[("in_stock", "0")]), ["notes"]);
        assert_eq!(names(&notes, &[]), ["notes"]);
        assert!(names(&notes, &[("in_stock", "1")]).is_empty());
    }

    #[test]
    fn a_field_waiting_for_a_hidden_one_is_hidden_too() {
        let chain = [when("reason", "kind", "other"), when("kind", "refund", "1")];
        assert!(names(&chain, &[("refund", "1"), ("kind", "other")]).is_empty());
        assert_eq!(names(&chain, &[("refund", "0"), ("kind", "other")]), ["reason", "kind"]);
    }

    #[test]
    fn a_long_chain_ends_at_its_first_hidden_field() {
        let chain = [when("a", "b", "1"), when("b", "c", "1"), when("c", "d", "1")];
        let values = |d| [("b", "1"), ("c", "1"), ("d", d)];
        assert!(names(&chain, &values("1")).is_empty());
        assert_eq!(names(&chain, &values("0")), ["a", "b", "c"]);
        // Nothing is what a field waiting for an empty one waits for.
        let empty = [when("a", "b", ""), when("b", "c", "1")];
        assert_eq!(names(&empty, &[("b", "x"), ("c", "0")]), ["b"]);
    }

    #[test]
    fn fields_waiting_for_each_other_end() {
        let pair = [when("a", "b", "1"), when("b", "a", "1")];
        assert!(names(&pair, &[("a", "1"), ("b", "1")]).is_empty());
        assert_eq!(names(&pair, &[("a", "1"), ("b", "0")]), ["a", "b"]);
    }
}

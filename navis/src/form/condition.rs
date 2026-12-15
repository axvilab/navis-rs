//! Fields shown only while another field holds some value, `.visible_when(..)`, as the server
//! reads what was sent: the fields hidden then, whose values aren't taken.

use std::collections::HashMap;

use super::*;

/// One field shown on a condition: while `other` holds one of `values`, as the form sends them.
#[derive(Clone, Debug)]
pub(crate) struct Condition {
    pub field: &'static str,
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

impl<M: Model> FormSpec<M> {
    /// The conditions of the fields that the form for a record, when `editing`, or for a new
    /// record, sends.
    pub(crate) fn conditions(&self, editing: bool) -> Vec<Condition> {
        let (hidden, disabled) = (self.hidden_in(editing), self.disabled_in(editing));
        self.fields
            .iter()
            .filter(|spec| !hidden.contains(&spec.field.name) && !disabled.contains(&spec.field.name))
            .filter_map(|spec| {
                let (other, values) = spec.when.as_ref()?;
                Some(Condition {
                    field: spec.field.name,
                    other,
                    values: values.clone(),
                    from: if hidden.contains(other) {
                        From::Absent
                    } else if disabled.contains(other) {
                        From::Shown
                    } else {
                        From::Sent
                    },
                    flag: self
                        .fields
                        .iter()
                        .any(|spec| spec.field.name == *other && spec.field.kind == ValueShape::Boolean),
                    empty: empty_list(&spec.field),
                })
            })
            .collect()
    }
}

/// What a list, a map or a field of several files that can't be left out is read from when the
/// form sends nothing for it.
fn empty_list(field: &Field) -> Option<serde_json::Value> {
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
        let text = match sent {
            serde_json::Value::Bool(flag) => flag.to_string(),
            serde_json::Value::Number(number) => number.to_string(),
            serde_json::Value::String(text) => text.clone(),
            _ => String::new(),
        };
        match text.as_str() {
            "true" | "on" | "yes" if self.flag => "1".to_owned(),
            "false" | "off" | "no" if self.flag => "0".to_owned(),
            _ => text,
        }
    }
}

/// The conditions whose field is hidden while the fields hold `values`. A field that is hidden
/// itself holds nothing for the fields that wait for it, as the form in the browser has it.
pub(crate) fn hidden<'a>(conditions: &'a [Condition], values: &HashMap<&str, String>) -> Vec<&'a Condition> {
    conditions
        .iter()
        .filter(|condition| !shown(condition, conditions, values, &mut Vec::new()))
        .collect()
}

/// Whether the condition holds; `asked` are the fields whose conditions led here, so two that
/// wait for each other end.
fn shown(
    condition: &Condition,
    all: &[Condition],
    values: &HashMap<&str, String>,
    asked: &mut Vec<&'static str>,
) -> bool {
    asked.push(condition.field);
    let other = all
        .iter()
        .find(|other| other.field == condition.other && !asked.contains(&other.field));
    let there = other.is_none_or(|other| shown(other, all, values, asked));
    let value = values.get(condition.other).filter(|_| there).map_or("", String::as_str);
    condition.values.iter().any(|wanted| wanted == value)
}

#[cfg(test)]
mod tests {
    use super::{Condition, From, hidden};
    use std::collections::HashMap;

    fn when(field: &'static str, other: &'static str, value: &str) -> Condition {
        Condition {
            field,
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
    fn fields_waiting_for_each_other_end() {
        let pair = [when("a", "b", "1"), when("b", "a", "1")];
        assert!(names(&pair, &[("a", "1"), ("b", "1")]).is_empty());
        assert_eq!(names(&pair, &[("a", "1"), ("b", "0")]), ["a", "b"]);
    }
}

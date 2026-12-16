//! Values as a form shows and sends them: money in whole units, dates with a time, lists.

use super::*;

/// An amount a field keeps in its currency's smallest unit as its box shows it: in whole units,
/// with the language's decimal separator, 1999 cents as `19.99`, or `19,99`.
pub(crate) fn minor_as_shown(amount: i128, currency: Currency, formats: &Formats) -> String {
    let digits = formats.currency_digits(currency.code());
    in_whole_units(amount, digits).replace('.', &formats.decimal_separator().to_string())
}

/// An amount kept in whole units, as the record or an action holds it (`19.99`, `20`), as a money
/// field shows it: with the currency's decimals and the language's separator (`19,99`, `20,00`).
/// What isn't an amount of the currency is shown as it is.
pub(crate) fn whole_as_shown(amount: &str, currency: Currency, formats: &Formats) -> String {
    let digits = formats.currency_digits(currency.code());
    in_smallest_units(amount, digits).map_or_else(
        || amount.to_owned(),
        |amount| minor_as_shown(i128::from(amount), currency, formats),
    )
}

/// An amount kept in a currency's smallest unit, written in whole units with `digits` decimals:
/// `1999` with 2 is `19.99`, `-5` is `-0.05`, `500` with 0 is `500`.
pub(crate) fn in_whole_units(amount: i128, digits: u32) -> String {
    if digits == 0 {
        return amount.to_string();
    }
    let unit = 10_u128.pow(digits);
    let sign = if amount < 0 { "-" } else { "" };
    let amount = amount.unsigned_abs();
    format!(
        "{sign}{}.{:0width$}",
        amount / unit,
        amount % unit,
        width = digits as usize
    )
}

/// What the user typed as an amount, in the currency's smallest unit: `19.99`, `19,99` and
/// `1 234.5` are read with `digits` decimals as `1999`, `1999` and `123450`. `None` when it isn't
/// an amount, or has more decimals than the currency, so the input struct's rules say so.
pub(crate) fn in_smallest_units(typed: &str, digits: u32) -> Option<i64> {
    let compact: String = typed.chars().filter(|c| !c.is_whitespace() && *c != '\'').collect();
    // The last separator is the decimal one; any before it group thousands.
    let point = compact.rfind(['.', ',']);
    let (whole, fraction) = match point {
        Some(at) => (&compact[..at], &compact[at + 1..]),
        None => (compact.as_str(), ""),
    };
    let whole: String = whole.chars().filter(|c| *c != '.' && *c != ',').collect();
    let (negative, whole) = match whole.strip_prefix('-') {
        Some(rest) => (true, rest.to_owned()),
        None => (false, whole),
    };
    let digits_only = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty() && fraction.is_empty()
        || !digits_only(&whole)
        || !digits_only(fraction)
        || fraction.len() > digits as usize
    {
        return None;
    }
    let unit = 10_i64.checked_pow(digits)?;
    let whole: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let fraction: i64 = if fraction.is_empty() {
        0
    } else {
        format!("{fraction:0<width$}", width = digits as usize).parse().ok()?
    };
    let amount = whole.checked_mul(unit)?.checked_add(fraction)?;
    Some(if negative { -amount } else { amount })
}

/// What the user typed as an amount without the separators that group its thousands, when
/// nothing else in it says which its last one is: `1,234` in English, where the decimals follow
/// a point, is `1234`. A separator the currency's `digits` can follow is the decimal one, as is
/// the language's own, `decimal`, unless it stands more than once.
pub(crate) fn without_groups(typed: &str, digits: u32, decimal: char) -> String {
    let mut separators = typed.chars().filter(|c| matches!(c, '.' | ','));
    let Some(separator) = separators.next() else {
        return typed.to_owned();
    };
    let others = separators.clone().count();
    let mut parts = typed.trim().trim_start_matches('-').split(separator);
    let first = parts.next().unwrap_or_default();
    let grouped = digits != 3
        && separators.all(|c| c == separator)
        && (separator != decimal || others > 0)
        && matches!(first.len(), 1..=3)
        && !first.starts_with('0')
        && parts.all(|part| part.len() == 3 && part.bytes().all(|byte| byte.is_ascii_digit()));
    if grouped {
        typed.replace(separator, "")
    } else {
        typed.to_owned()
    }
}

/// How a date with a time is written in a form: what `<input type="datetime-local">` sends.
pub(crate) const LOCAL: &str = "%Y-%m-%dT%H:%M";

/// A time of a record whose box shows less than the record keeps: a box goes to the minute, and
/// doesn't tell the two hours of a clock set back apart.
pub(crate) struct ExactTime {
    pub field: &'static str,
    /// What the box shows, and sends when nobody changes it.
    pub shown: String,
    /// The record's own value, as the input struct reads it.
    pub exact: String,
}

/// How a list or map is edited, which also says how the panel tidies what it sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ListShape {
    /// Words or numbers added one by one: a `Vec<String>`.
    Tags,
    /// Some of an enum's values, ticked: a `Vec<Status>`.
    Choices,
    /// Rows of a struct's fields, such as a `Vec<Part>`; `booleans` are its yes-or-no fields.
    Rows { booleans: Vec<&'static str> },
    /// The records of a has-many the form writes: `key` is the row's field of its record's key,
    /// `flags` its yes-or-no fields.
    Records {
        key: &'static str,
        flags: Vec<&'static str>,
    },
    /// Values under names the user types: a `BTreeMap<String, String>`.
    Pairs,
}

/// What a form says of the rows it showed, besides the rows: `_shown[lines][]`, the keys of their
/// records.
pub(crate) const SHOWN: &str = "_shown";

/// In a row without the script, the box that removes it, and the key of the record a copy's row
/// starts from.
pub(crate) const REMOVE: &str = "_remove";
pub(crate) const COPY: &str = "_copy";

/// In a row without the script, what its "Choose…" button sends: the form goes to the page a record
/// is chosen on for this row.
pub(crate) const CHOOSE: &str = "_choose";

/// How a field of this kind is edited as a list, when it is one a form can edit.
pub(crate) fn list_shape(kind: &ValueShape) -> Option<ListShape> {
    let plain = |kind: &ValueShape| matches!(kind, ValueShape::Text | ValueShape::Integer | ValueShape::Number);
    match kind {
        ValueShape::List(item) if plain(item) => Some(ListShape::Tags),
        ValueShape::List(item) if matches!(**item, ValueShape::Choice(_)) => Some(ListShape::Choices),
        ValueShape::List(item) => match &**item {
            // A row holds fields edited in one box each.
            ValueShape::Group(fields)
                if !fields.is_empty()
                    && fields.iter().all(|field| {
                        matches!(
                            field.kind,
                            ValueShape::Text
                                | ValueShape::Integer
                                | ValueShape::Number
                                | ValueShape::Boolean
                                | ValueShape::Choice(_)
                                | ValueShape::Date
                                | ValueShape::Time
                        )
                    }) =>
            {
                Some(ListShape::Rows {
                    booleans: fields
                        .iter()
                        .filter(|field| field.kind == ValueShape::Boolean)
                        .map(|field| field.name)
                        .collect(),
                })
            }
            _ => None,
        },
        ValueShape::Map(value) if plain(value) => Some(ListShape::Pairs),
        _ => None,
    }
}

/// What a form sent for a list or map, as its input struct reads it. A form sends a list as an
/// array or as an object keyed by position, and leaves out a list with nothing in it; it sends
/// named values as rows of a name and a value. Empty items, blank rows and rows without a name
/// are dropped, and a row's unticked boxes are `0`.
pub(crate) fn tidy_list(sent: Option<serde_json::Value>, shape: &ListShape) -> serde_json::Value {
    use serde_json::Value;

    let blank = |value: &Value| match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        _ => false,
    };
    let items: Vec<Value> = match sent {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items,
        // Named values a client sends as they are.
        Some(Value::Object(map)) if *shape == ListShape::Pairs && !map.values().all(Value::is_object) => {
            return Value::Object(map);
        }
        Some(Value::Object(map)) => {
            let mut entries: Vec<(String, Value)> = map.into_iter().collect();
            entries.sort_by_key(|(key, _)| key.parse::<u64>().unwrap_or(u64::MAX));
            entries.into_iter().map(|(_, item)| item).collect()
        }
        Some(item) => vec![item],
    };
    match shape {
        ListShape::Tags | ListShape::Choices => Value::Array(items.into_iter().filter(|item| !blank(item)).collect()),
        ListShape::Rows { booleans } => Value::Array(
            items
                .into_iter()
                .filter_map(|row| {
                    let Value::Object(mut row) = row else { return None };
                    let typed = row
                        .iter()
                        .any(|(name, value)| !booleans.contains(&name.as_str()) && !blank(value));
                    if !typed {
                        return None;
                    }
                    for name in booleans {
                        row.entry(*name).or_insert_with(|| Value::from("0"));
                    }
                    Some(Value::Object(row))
                })
                .collect(),
        ),
        // A row stays in its place whatever it holds once it has a record.
        ListShape::Records { key, flags } => Value::Array(
            items
                .into_iter()
                .filter(|row| {
                    let Value::Object(row) = row else { return false };
                    let typed = |(name, value): (&String, &Value)| !flags.contains(&name.as_str()) && !blank(value);
                    let removed = row.get(REMOVE).is_some_and(|box_| !blank(box_) && *box_ != "0");
                    !removed && (row.get(*key).is_some_and(|key| !blank(key)) || row.iter().any(typed))
                })
                .collect(),
        ),
        ListShape::Pairs => Value::Object(
            items
                .into_iter()
                .filter_map(|row| {
                    let key = row.get("key")?.as_str()?.trim().to_owned();
                    let value = row.get("value").cloned().unwrap_or(Value::from(""));
                    (!key.is_empty()).then_some((key, value))
                })
                .collect(),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::{in_smallest_units, in_whole_units, without_groups};

    #[test]
    fn what_a_form_sends_for_a_list_is_tidied() {
        use super::{ListShape, tidy_list};
        use serde_json::json;

        assert_eq!(tidy_list(None, &ListShape::Tags), json!([]));
        assert_eq!(
            tidy_list(Some(json!(["rope", " ", "", "knot"])), &ListShape::Tags),
            json!(["rope", "knot"])
        );
        assert_eq!(tidy_list(Some(json!("rope")), &ListShape::Tags), json!(["rope"]));
        assert_eq!(
            tidy_list(Some(json!({ "1": "b", "0": "a" })), &ListShape::Choices),
            json!(["a", "b"])
        );

        let rows = ListShape::Rows {
            booleans: vec!["spare"],
        };
        assert_eq!(
            tidy_list(
                Some(json!([
                    { "name": "Shackle", "quantity": "2", "spare": "1" },
                    { "name": "", "quantity": "" },
                    { "name": "Rope", "quantity": "" },
                ])),
                &rows
            ),
            json!([
                { "name": "Shackle", "quantity": "2", "spare": "1" },
                { "name": "Rope", "quantity": "", "spare": "0" },
            ])
        );

        assert_eq!(
            tidy_list(
                Some(json!([
                    { "key": "Colour", "value": "Red" },
                    { "key": " ", "value": "lost" },
                    { "key": "Length", "value": "10 m" },
                ])),
                &ListShape::Pairs
            ),
            json!({ "Colour": "Red", "Length": "10 m" })
        );
        assert_eq!(
            tidy_list(Some(json!({ "Colour": "Red" })), &ListShape::Pairs),
            json!({ "Colour": "Red" })
        );
        assert_eq!(tidy_list(None, &ListShape::Pairs), json!({}));
    }

    #[test]
    fn money_is_edited_in_whole_units() {
        assert_eq!(in_whole_units(1999, 2), "19.99");
        assert_eq!(in_whole_units(5, 2), "0.05");
        assert_eq!(in_whole_units(-5, 2), "-0.05");
        assert_eq!(in_whole_units(500, 0), "500");
        assert_eq!(in_whole_units(1234, 3), "1.234");
    }

    #[test]
    fn a_separator_before_three_digits_groups_thousands() {
        let read = |typed: &str, digits, decimal| in_smallest_units(&without_groups(typed, digits, decimal), digits);
        assert_eq!(read("1,234", 2, '.'), Some(123_400));
        assert_eq!(read("-1,234", 2, '.'), Some(-123_400));
        assert_eq!(read("1.234", 2, ','), Some(123_400));
        assert_eq!(read("1,234,567", 2, '.'), Some(123_456_700));
        assert_eq!(read("1.234.567", 2, '.'), Some(123_456_700));
        assert_eq!(read("1,000", 0, '.'), Some(1000));
        assert_eq!(read("1,234.50", 2, '.'), Some(123_450));
        assert_eq!(read("19,99", 2, '.'), Some(1999));
        // The language's own decimal separator, or no group of thousands: too many decimals.
        assert_eq!(read("19.999", 2, '.'), None);
        assert_eq!(read("19,999", 2, ','), None);
        assert_eq!(read("0,125", 2, '.'), None);
        assert_eq!(read("1234,567", 2, '.'), None);
        assert_eq!(read("1,234.567", 2, '.'), None);
        // A currency with three decimals takes them after either separator.
        assert_eq!(read("1,234", 3, '.'), Some(1234));
    }

    #[test]
    fn typed_amounts_are_read_in_the_smallest_unit() {
        assert_eq!(in_smallest_units("19.99", 2), Some(1999));
        assert_eq!(in_smallest_units("19,99", 2), Some(1999));
        assert_eq!(in_smallest_units("19.9", 2), Some(1990));
        assert_eq!(in_smallest_units("19", 2), Some(1900));
        assert_eq!(in_smallest_units(".5", 2), Some(50));
        assert_eq!(in_smallest_units("1 234,50", 2), Some(123_450));
        assert_eq!(in_smallest_units("1,234.50", 2), Some(123_450));
        assert_eq!(in_smallest_units("1\u{a0}234", 2), Some(123_400));
        assert_eq!(in_smallest_units("-3.10", 2), Some(-310));
        assert_eq!(in_smallest_units("500", 0), Some(500));
        assert_eq!(
            in_smallest_units("19.999", 2),
            None,
            "more decimals than the currency has"
        );
        assert_eq!(in_smallest_units("5.5", 0), None);
        assert_eq!(in_smallest_units("abc", 2), None);
        assert_eq!(in_smallest_units("", 2), None);
        assert_eq!(in_smallest_units("-", 2), None);
    }
}

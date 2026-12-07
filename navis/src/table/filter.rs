//! Filters: a table's rows narrowed by the values of its columns.
//!
//! A filter's kind follows its column's type: one or more of an enum's values, yes or no, a range
//! of dates or numbers, or words a text contains. Its state lives in the address, one readable
//! pair a filter: `?status=active,draft&released_on=2026-01-01..2026-03-31&price_cents=..50`.
//! A form without the script sends a range as `released_on:from` and `released_on:to`, which
//! read the same.

use std::any::TypeId;
use std::sync::Arc;

use laravel::db::{Condition, col};
use laravel::model::RelationCount;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use serde::de::DeserializeOwned;

use crate::form::probe::{self, FieldKind};

/// The names the address keeps for the table itself, which no filter may take.
pub(crate) const RESERVED: [&str; 5] = ["search", "sort", "page", "per_page", "view"];

/// The longest value of a filter the address may give; the rest is dropped.
const LONGEST: usize = 200;

/// What a filter asks for, by its column's type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FilterKind {
    /// Any of the enum's values, as the database keeps them.
    Choice(Vec<&'static str>),
    Boolean,
    Date,
    /// A point in time, chosen by the days on the panel's clock.
    Moment,
    Number {
        whole: bool,
    },
    Text,
    /// Rows whose belongs-to leads to any of the records picked, or whose to-many relation
    /// holds any of them, by their keys.
    Records,
    /// Rows with related records, or without any: yes or no.
    Has,
    /// Rows with at least a number of related records.
    AtLeast,
}

/// The most records a filter by records keeps from the address.
const MOST_RECORDS: usize = 50;

/// A filter of a table.
#[derive(Clone, Debug)]
pub(crate) struct FilterSpec {
    /// The column's or relation's name, which is also the filter's name in the address.
    pub name: &'static str,
    pub kind: FilterKind,
    /// How long typing in its boxes pauses before it applies; the panel's when not set.
    pub debounce: Option<std::time::Duration>,
    /// The relation a filter of [`FilterKind::Records`], [`FilterKind::Has`] or
    /// [`FilterKind::AtLeast`] goes through.
    pub relation: Option<FilterRelation>,
}

/// The relation a filter goes through: the condition on its related records is built when the
/// table is read, from the records the user sees through the related resource.
#[derive(Clone)]
pub(crate) enum FilterRelation {
    /// A belongs-to: the rows hold the related record's key, or its column `owner`, in
    /// `foreign_key`.
    BelongsTo {
        related: TypeId,
        foreign_key: &'static str,
        owner: Option<crate::relation::Owner>,
    },
    /// A has-many or many-to-many: whether a related record meets a condition, and how many do.
    Many {
        related: TypeId,
        exists_where: Arc<dyn Fn(Condition) -> Condition + Send + Sync>,
        count_where: Arc<dyn Fn(Condition) -> RelationCount + Send + Sync>,
    },
}

impl FilterRelation {
    /// The related model.
    pub(crate) const fn related(&self) -> TypeId {
        match self {
            Self::BelongsTo { related, .. } | Self::Many { related, .. } => *related,
        }
    }
}

impl std::fmt::Debug for FilterRelation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BelongsTo { foreign_key, .. } => write!(formatter, "BelongsTo({foreign_key})"),
            Self::Many { .. } => formatter.write_str("Many"),
        }
    }
}

impl FilterSpec {
    /// The filter of a column of type `T`.
    ///
    /// # Panics
    ///
    /// When `T` is a kind no filter is made for, such as a list.
    pub(crate) fn of<T: DeserializeOwned>(name: &'static str, model: &str) -> Self {
        assert!(
            !RESERVED.contains(&name),
            "Navis: the table of `{model}` filters by `{name}`, a name the table's address keeps for itself"
        );
        let kind = match probe::kind_of::<T>().0 {
            FieldKind::Choice(values) => FilterKind::Choice(values),
            FieldKind::Boolean => FilterKind::Boolean,
            FieldKind::Date => FilterKind::Date,
            FieldKind::Moment | FieldKind::DateTime => FilterKind::Moment,
            FieldKind::Integer => FilterKind::Number { whole: true },
            FieldKind::Number => FilterKind::Number { whole: false },
            FieldKind::Text => FilterKind::Text,
            other => panic!("Navis: the table of `{model}` can't filter by `{name}`, which holds {other:?}"),
        };
        Self {
            name,
            kind,
            debounce: None,
            relation: None,
        }
    }

    /// The filter of a relation named `name`, of the kind `kind`.
    pub(crate) fn of_relation(name: &'static str, relation: FilterRelation, kind: FilterKind, model: &str) -> Self {
        assert!(
            !RESERVED.contains(&name),
            "Navis: the table of `{model}` filters by `{name}`, a name the table's address keeps for itself"
        );
        Self {
            name,
            kind,
            debounce: None,
            relation: Some(relation),
        }
    }
}

/// What a filter is set to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Chosen {
    Choices(Vec<&'static str>),
    Flag(bool),
    /// Either end may be open. Dates and numbers as the address writes them.
    Range {
        from: Option<String>,
        to: Option<String>,
    },
    Text(String),
    /// The related records' keys, as the address writes them.
    Records(Vec<String>),
    /// The fewest related records a row has.
    AtLeast(u64),
}

impl Chosen {
    /// The value as the address writes it.
    pub(crate) fn text(&self) -> String {
        match self {
            Self::Choices(values) => values.join(","),
            Self::Flag(flag) => if *flag { "yes" } else { "no" }.to_owned(),
            Self::Range { from, to } => {
                format!("{}..{}", from.as_deref().unwrap_or(""), to.as_deref().unwrap_or(""))
            }
            Self::Text(text) => text.clone(),
            Self::Records(keys) => keys.join(","),
            Self::AtLeast(count) => count.to_string(),
        }
    }
}

/// The pairs of an address's query string that aren't the table's own, as one text a name:
/// repeated names joined by commas, and the ends of a range put together.
pub(crate) fn raw(query: Option<&str>) -> Vec<(String, String)> {
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut put = |name: &str, value: &str, join: &dyn Fn(&str, &str) -> String| match pairs
        .iter_mut()
        .find(|(kept, _)| kept == name)
    {
        Some((_, kept)) => *kept = join(kept, value),
        None => pairs.push((name.to_owned(), join("", value))),
    };
    for (name, value) in form_urlencoded::parse(query.unwrap_or("").as_bytes()) {
        if RESERVED.contains(&name.as_ref()) || value.len() > LONGEST {
            continue;
        }
        if let Some(name) = name.strip_suffix(":from") {
            put(name, &value, &|kept, from| match kept.split_once("..") {
                Some((_, to)) => format!("{from}..{to}"),
                None => format!("{from}.."),
            });
        } else if let Some(name) = name.strip_suffix(":to") {
            put(name, &value, &|kept, to| match kept.split_once("..") {
                Some((from, _)) => format!("{from}..{to}"),
                None => format!("..{to}"),
            });
        } else {
            put(&name, &value, &|kept, value| {
                if kept.is_empty() {
                    value.to_owned()
                } else {
                    format!("{kept},{value}")
                }
            });
        }
    }
    pairs
}

/// What the address's text sets `filter` to; nothing when it sets nothing it understands.
pub(crate) fn read(filter: &FilterSpec, text: &str) -> Option<Chosen> {
    let text = text.trim();
    match &filter.kind {
        FilterKind::Choice(values) => {
            let mut chosen: Vec<&'static str> = Vec::new();
            for part in text.split(',') {
                if let Some(value) = values.iter().find(|value| **value == part.trim())
                    && !chosen.contains(value)
                {
                    chosen.push(value);
                }
            }
            // In the enum's own order, so one choice has one address.
            chosen.sort_by_key(|value| values.iter().position(|known| known == value));
            (!chosen.is_empty()).then_some(Chosen::Choices(chosen))
        }
        FilterKind::Records => {
            let mut keys: Vec<String> = Vec::new();
            for part in text.split(',').map(str::trim) {
                if !part.is_empty() && !keys.iter().any(|key| key == part) && keys.len() < MOST_RECORDS {
                    keys.push(part.to_owned());
                }
            }
            (!keys.is_empty()).then_some(Chosen::Records(keys))
        }
        FilterKind::Boolean | FilterKind::Has => match text {
            "yes" | "1" | "true" => Some(Chosen::Flag(true)),
            "no" | "0" | "false" => Some(Chosen::Flag(false)),
            _ => None,
        },
        FilterKind::Date | FilterKind::Moment | FilterKind::Number { .. } => {
            let (from, to) = text.split_once("..").unwrap_or((text, text));
            let end = |part: &str| {
                let part = part.trim();
                let fits = match filter.kind {
                    FilterKind::Number { .. } => number(part).is_some(),
                    _ => part.parse::<Date>().is_ok(),
                };
                (!part.is_empty() && fits).then(|| part.to_owned())
            };
            let (from, to) = (end(from), end(to));
            (from.is_some() || to.is_some()).then_some(Chosen::Range { from, to })
        }
        FilterKind::Text => (!text.is_empty()).then(|| Chosen::Text(text.to_owned())),
        // At least none is every row: no filter.
        FilterKind::AtLeast => text.parse::<u64>().ok().filter(|count| *count > 0).map(Chosen::AtLeast),
    }
}

/// A number as people type it: a point or a comma before the fraction, spaces between thousands.
fn number(text: &str) -> Option<f64> {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    compact
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|number| number.is_finite())
}

/// How a number of the address becomes a number of the column: money kept in its smallest unit
/// is typed in whole units.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Units {
    /// The column keeps whole numbers.
    pub whole: bool,
    /// The digits of the currency's smallest unit, for money kept in it.
    pub minor_digits: Option<u32>,
}

/// The condition a row must meet for `filter` set to `chosen`; `zone` is the panel's clock. A
/// relation's filter has none here: its condition reads the related resource's records.
pub(crate) fn condition(filter: &FilterSpec, chosen: &Chosen, units: Units, zone: &TimeZone) -> Option<Condition> {
    let column = || col(filter.name);
    if filter.relation.is_some() {
        return None;
    }
    match chosen {
        Chosen::Choices(values) => {
            let values: Vec<String> = values.iter().map(|value| (*value).to_owned()).collect();
            Some(column().is_in(values))
        }
        Chosen::Flag(flag) => Some(column().eq(*flag)),
        Chosen::Text(text) => Some(column().contains(text.as_str())),
        Chosen::Records(_) | Chosen::AtLeast(_) => None,
        Chosen::Range { from, to } => {
            let mut ends = Vec::new();
            match filter.kind {
                FilterKind::Date => {
                    if let Some(from) = from.as_deref().and_then(|from| from.parse::<Date>().ok()) {
                        ends.push(column().ge(from));
                    }
                    if let Some(to) = to.as_deref().and_then(|to| to.parse::<Date>().ok()) {
                        ends.push(column().le(to));
                    }
                }
                FilterKind::Moment => {
                    // From the first moment of the first day to the first moment after the last.
                    let start = |date: Date| zone.to_timestamp(date.at(0, 0, 0, 0)).ok();
                    if let Some(from) = from
                        .as_deref()
                        .and_then(|from| from.parse::<Date>().ok())
                        .and_then(start)
                    {
                        ends.push(column().ge(from));
                    }
                    let after = to
                        .as_deref()
                        .and_then(|to| to.parse::<Date>().ok())
                        .and_then(|to| to.tomorrow().ok())
                        .and_then(start);
                    if let Some(after) = after {
                        ends.push(column().lt(after));
                    }
                }
                FilterKind::Number { .. } => match units.minor_digits {
                    // Money kept in its smallest unit is read digit by digit, never through a
                    // float: 19.99 is 1999 cents exactly.
                    Some(digits) => {
                        if let Some(from) = from.as_deref().and_then(|from| in_minor_units(from, digits, true)) {
                            ends.push(column().ge(from));
                        }
                        if let Some(to) = to.as_deref().and_then(|to| in_minor_units(to, digits, false)) {
                            ends.push(column().le(to));
                        }
                    }
                    None => {
                        if let Some(from) = from.as_deref().and_then(number) {
                            ends.push(compare(column(), from, units, true));
                        }
                        if let Some(to) = to.as_deref().and_then(number) {
                            ends.push(compare(column(), to, units, false));
                        }
                    }
                },
                _ => {}
            }
            (!ends.is_empty()).then(|| laravel::db::all(ends))
        }
    }
}

/// An amount typed in whole units (`19,99`, `1 234.5`, `-1.10`) as a bound in the currency's
/// smallest unit, which has `digits` decimals: 1999 for 19.99 in cents. An amount finer than the
/// unit is rounded inwards, so the range holds only whole units between its ends: from 1.005
/// means from 101, up to 1.005 means up to 100. `None` when it isn't an amount.
pub(crate) fn in_minor_units(typed: &str, digits: u32, from: bool) -> Option<i64> {
    let fraction = typed
        .rfind(['.', ','])
        .map_or(0, |at| typed[at + 1..].chars().filter(char::is_ascii_digit).count());
    let finer = u32::try_from(fraction).ok()?.max(digits);
    let amount = crate::form::in_smallest_units(typed, finer)?;
    let scale = 10_i64.checked_pow(finer - digits)?;
    // Floor up to the bound, ceiling from it; `div_euclid` floors for a positive divisor.
    Some(if from {
        -(amount.checked_neg()?.div_euclid(scale))
    } else {
        amount.div_euclid(scale)
    })
}

/// `column >= number` or `column <= number`, in the column's units.
fn compare(column: laravel::db::Expr, number: f64, units: Units, from: bool) -> Condition {
    if units.whole {
        // Whole numbers between the ends: from 2.5 means from 3, to 2.5 means to 2.
        let end = if from { number.ceil() } else { number.floor() };
        // Ends a column can hold: any number past `i64` holds no row anyway.
        #[allow(clippy::cast_possible_truncation)]
        let end = end.clamp(i64::MIN as f64, i64::MAX as f64) as i64;
        if from { column.ge(end) } else { column.le(end) }
    } else if from {
        column.ge(number)
    } else {
        column.le(number)
    }
}

#[cfg(test)]
mod tests {
    use super::{Chosen, FilterKind, FilterSpec, in_minor_units, raw, read};

    fn spec(kind: FilterKind) -> FilterSpec {
        FilterSpec {
            name: "x",
            kind,
            debounce: None,
            relation: None,
        }
    }

    #[test]
    fn the_address_is_read_into_one_text_a_filter() {
        assert_eq!(
            raw(Some(
                "search=rope&status=active&status=draft&released_on%3Afrom=2026-01-01&released_on%3Ato=2026-02-01&page=2"
            )),
            vec![
                ("status".to_owned(), "active,draft".to_owned()),
                ("released_on".to_owned(), "2026-01-01..2026-02-01".to_owned()),
            ]
        );
        assert_eq!(
            raw(Some("price%3Ato=50")),
            vec![("price".to_owned(), "..50".to_owned())]
        );
    }

    #[test]
    fn values_a_filter_does_not_know_are_left_out() {
        let choice = spec(FilterKind::Choice(vec!["active", "draft", "archived"]));
        assert_eq!(
            read(&choice, "archived,nope,active,active"),
            Some(Chosen::Choices(vec!["active", "archived"]))
        );
        assert_eq!(read(&choice, "nope"), None);
        assert_eq!(read(&spec(FilterKind::Boolean), "maybe"), None);
        assert_eq!(read(&spec(FilterKind::Date), "2026-13-01..x"), None);
        assert_eq!(
            read(&spec(FilterKind::Date), "2026-01-01..soon"),
            Some(Chosen::Range {
                from: Some("2026-01-01".into()),
                to: None
            })
        );
        assert_eq!(
            read(&spec(FilterKind::Number { whole: true }), "..12,5"),
            Some(Chosen::Range {
                from: None,
                to: Some("12,5".into())
            })
        );
        assert_eq!(read(&spec(FilterKind::Text), "  "), None);
        assert_eq!(
            read(&spec(FilterKind::Records), " 7, 3,,7 "),
            Some(Chosen::Records(vec!["7".into(), "3".into()]))
        );
        assert_eq!(read(&spec(FilterKind::Records), ","), None);
        assert_eq!(read(&spec(FilterKind::Has), "no"), Some(Chosen::Flag(false)));
        assert_eq!(read(&spec(FilterKind::AtLeast), " 3 "), Some(Chosen::AtLeast(3)));
        assert_eq!(read(&spec(FilterKind::AtLeast), "0"), None);
        assert_eq!(read(&spec(FilterKind::AtLeast), "-2"), None);
        assert_eq!(read(&spec(FilterKind::AtLeast), "two"), None);
    }

    #[test]
    fn a_chosen_value_writes_back_as_it_reads() {
        let date = spec(FilterKind::Date);
        let chosen = read(&date, "2026-01-01..").unwrap();
        assert_eq!(chosen.text(), "2026-01-01..");
        assert_eq!(read(&date, &chosen.text()), Some(chosen));
    }

    #[test]
    fn money_bounds_are_read_digit_by_digit() {
        // In cents, as typed in any language, exactly at the ends.
        assert_eq!(in_minor_units("19.99", 2, false), Some(1999));
        assert_eq!(in_minor_units("19,99", 2, false), Some(1999));
        assert_eq!(in_minor_units("1.10", 2, true), Some(110));
        assert_eq!(in_minor_units("1,1", 2, true), Some(110));
        assert_eq!(in_minor_units("1 234,50", 2, true), Some(123_450));
        assert_eq!(in_minor_units("1.234,50", 2, false), Some(123_450));
        assert_eq!(in_minor_units("20", 2, true), Some(2000));
        assert_eq!(in_minor_units("-1.10", 2, true), Some(-110));
        assert_eq!(in_minor_units("-19,99", 2, false), Some(-1999));
        // Finer than a cent: inwards, so only whole cents between the ends.
        assert_eq!(in_minor_units("1.005", 2, true), Some(101));
        assert_eq!(in_minor_units("1.005", 2, false), Some(100));
        assert_eq!(in_minor_units("-1.005", 2, true), Some(-100));
        assert_eq!(in_minor_units("-1.005", 2, false), Some(-101));
        // A currency without decimals, and one with three.
        assert_eq!(in_minor_units("1500", 0, true), Some(1500));
        assert_eq!(in_minor_units("1.5", 0, true), Some(2));
        assert_eq!(in_minor_units("1.5", 0, false), Some(1));
        assert_eq!(in_minor_units("2.125", 3, false), Some(2125));
        assert_eq!(in_minor_units("cheap", 2, true), None);
    }
}

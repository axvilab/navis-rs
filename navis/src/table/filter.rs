//! Filters: a table's rows narrowed by the values of its columns.
//!
//! A filter's kind follows its column's type: one or more of an enum's values, yes or no, a range
//! of dates or numbers, or words a text contains. Its state lives in the address, one readable
//! pair a filter: `?status=active,draft&released_on=2026-01-01..2026-03-31&price_cents=..50`.
//! A form without the script sends a range as `released_on:from` and `released_on:to`, which
//! read the same.

use std::any::{Any, TypeId};
use std::sync::Arc;

use laravel::db::{Condition, col};
use laravel::model::RelationCount;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use serde::de::DeserializeOwned;

use crate::allowed::Rules;
use crate::form::probe::{self, ValueShape};
use crate::format::Formats;
use crate::kind::{
    ChoiceFilter, DateRangeFilter, FilterContext, Filters, MinorMoneyKind, MoneyKind, NumberRangeFilter, TextFilter,
    YesNoFilter,
};

/// The names the address keeps for the table itself, which no filter may take.
pub(crate) const RESERVED: [&str; 7] = ["search", "sort", "page", "per_page", "view", "tab", "group"];

/// The longest value of a filter the address may give; the rest is dropped.
const LONGEST: usize = 200;

/// The ends of a range on a day, each as its text.
type EndsOn = dyn Fn(Date) -> (Option<String>, Option<String>) + Send + Sync;

/// What a filter is set to until the user says otherwise.
#[derive(Clone)]
pub(crate) enum Starts {
    /// These values, as their text.
    Values(Vec<String>),
    /// The range worked out from the day it is.
    Range(Arc<EndsOn>),
}

impl std::fmt::Debug for Starts {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Values(values) => write!(formatter, "Values({values:?})"),
            Self::Range(_) => formatter.write_str("Range"),
        }
    }
}

/// What a filter asks for: what its kind says, or, through a relation, of the related records.
#[derive(Clone, Debug)]
pub(crate) enum FilterShape {
    /// A column's filter, by its kind.
    Kind(Filters),
    /// Rows whose belongs-to leads to any of the records picked, or whose to-many relation
    /// holds any of them, by their keys.
    Records,
    /// Rows whose morph-to leads to records of any of the models picked, by their morph names.
    Kinds,
    /// Rows with related records, or without any: yes or no.
    Has,
    /// Rows with at least a number of related records.
    AtLeast,
}

/// The most records a filter by records keeps from the address.
const MOST_RECORDS: usize = 50;

/// The most values of one filter the address gives; more are left out.
const MOST_VALUES: usize = 200;

/// A filter of a table.
#[derive(Clone, Debug)]
pub(crate) struct FilterSpec {
    /// The column's or relation's name, which is also the filter's name in the address.
    pub name: &'static str,
    pub shape: FilterShape,
    /// The values of the enum a column's filter is of, which mark the table's column of it.
    pub values: Option<Vec<&'static str>>,
    /// The panel's range of numbers, chosen by the column's type: the money of the table's
    /// column of the same name replaces it at start.
    pub plain_number: bool,
    /// How long typing in its boxes pauses before it applies; the panel's when not set.
    pub debounce: Option<std::time::Duration>,
    /// What it is set to when the list opens.
    pub starts: Option<Starts>,
    /// The relation a filter of any shape but [`FilterShape::Kind`] goes through.
    pub relation: Option<FilterRelation>,
    /// Who gets the filter; for anyone else the table doesn't have it.
    pub rules: Rules,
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
    /// A morph-to: the rows hold the morph name of the related record's model in `type_column`
    /// and its key in `id_column`; `parses` says whether a name is of one of its models.
    Morph {
        type_column: &'static str,
        id_column: &'static str,
        parses: fn(&str) -> bool,
    },
}

impl FilterRelation {
    /// The related model; none for a morph-to, which has several.
    pub(crate) const fn related(&self) -> Option<TypeId> {
        match self {
            Self::BelongsTo { related, .. } | Self::Many { related, .. } => Some(*related),
            Self::Morph { .. } => None,
        }
    }
}

impl std::fmt::Debug for FilterRelation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::BelongsTo { foreign_key, .. } => write!(formatter, "BelongsTo({foreign_key})"),
            Self::Many { .. } => formatter.write_str("Many"),
            Self::Morph { id_column, .. } => write!(formatter, "Morph({id_column})"),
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
        let probed = probe::kind_of::<T>().0;
        let plain_number = matches!(probed, ValueShape::Integer | ValueShape::Number);
        let mut values = None;
        let kind = match probed {
            ValueShape::Choice(choices) => {
                values = Some(choices.clone());
                Filters::new::<_, ()>(ChoiceFilter { values: choices })
            }
            ValueShape::Boolean => Filters::new::<_, bool>(YesNoFilter),
            ValueShape::Date => Filters::new::<_, Date>(DateRangeFilter { moments: false }),
            ValueShape::Moment | ValueShape::DateTime => Filters::new::<_, Date>(DateRangeFilter { moments: true }),
            ValueShape::Integer => Filters::new::<_, i64>(NumberRangeFilter { whole: true }),
            ValueShape::Number => Filters::new::<_, f64>(NumberRangeFilter { whole: false }),
            ValueShape::Text => Filters::new::<_, String>(TextFilter),
            other => panic!("Navis: the table of `{model}` can't filter by `{name}`, which holds {other:?}"),
        };
        Self {
            name,
            plain_number,
            shape: FilterShape::Kind(kind),
            values,
            debounce: None,
            starts: None,
            relation: None,
            rules: Rules::default(),
        }
    }

    /// The filter of a relation named `name`, of the kind `kind`.
    pub(crate) fn of_relation(name: &'static str, relation: FilterRelation, shape: FilterShape, model: &str) -> Self {
        assert!(
            !RESERVED.contains(&name),
            "Navis: the table of `{model}` filters by `{name}`, a name the table's address keeps for itself"
        );
        Self {
            name,
            shape,
            values: None,
            plain_number: false,
            debounce: None,
            starts: None,
            relation: Some(relation),
            rules: Rules::default(),
        }
    }
}

/// What a filter is set to.
#[derive(Clone)]
pub(crate) enum Chosen {
    /// What a column's filter is set to, as its kind reads it.
    Kind(Arc<dyn Any + Send + Sync>),
    /// Whether a row has related records.
    Flag(bool),
    /// The related records' keys, as the address writes them.
    Records(Vec<String>),
    /// The morph names of the related records' models.
    Kinds(Vec<String>),
    /// The fewest related records a row has.
    AtLeast(u64),
}

impl std::fmt::Debug for Chosen {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Kind(_) => formatter.write_str("Kind"),
            Self::Flag(flag) => write!(formatter, "Flag({flag})"),
            Self::Records(keys) => write!(formatter, "Records({keys:?})"),
            Self::Kinds(kinds) => write!(formatter, "Kinds({kinds:?})"),
            Self::AtLeast(count) => write!(formatter, "AtLeast({count})"),
        }
    }
}

impl FilterSpec {
    /// The column of the rows it reads: a belongs-to's or a morph-to's key, else the one it is
    /// named after.
    pub(crate) fn held(&self) -> &'static str {
        match &self.relation {
            Some(FilterRelation::BelongsTo { foreign_key, .. }) => foreign_key,
            Some(FilterRelation::Morph { id_column, .. }) => id_column,
            _ => self.name,
        }
    }

    /// What it is set to when the list opens on the day `today`, as the address writes it.
    pub(crate) fn opens_with(&self, today: Date) -> Option<String> {
        self.set_to(self.starts.as_ref()?, today)
    }

    /// `values` on the day `today`, as the address writes it once the filter is set to them;
    /// `None` when it can't be.
    pub(crate) fn set_to(&self, values: &Starts, today: Date) -> Option<String> {
        let text = values.text(self, today);
        read(self, &text).map(|chosen| self.write(&chosen))
    }

    /// Whether it asks for a range, so a value alone doesn't set it.
    pub(crate) fn asks_for_range(&self) -> bool {
        let FilterShape::Kind(kind) = &self.shape else {
            return false;
        };
        kind.kind::<NumberRangeFilter>().is_some()
            || kind.kind::<DateRangeFilter>().is_some()
            || kind.kind::<MoneyKind>().is_some()
            || kind.kind::<MinorMoneyKind>().is_some()
    }

    /// Stops at start when the filter can't be set to what it starts with.
    pub(super) fn check_starts(&self, model: &str) {
        let (Some(starts), FilterShape::Kind(kind)) = (&self.starts, &self.shape) else {
            return;
        };
        let name = self.name;
        if let Starts::Values(values) = starts {
            assert!(
                !self.asks_for_range(),
                "Navis: the table of `{model}` starts its filter `{name}` with a value, but it asks for a range; use `.default_range(..)`"
            );
            let one = kind.kind::<TextFilter>().is_some() || kind.kind::<YesNoFilter>().is_some();
            assert!(
                !one || values.len() == 1,
                "Navis: the table of `{model}` starts its filter `{name}` with {} values, but it is set to one; only a filter of choices takes `.default_value(..)` again",
                values.len()
            );
        }
        let text = starts.text(self, TimeZone::UTC.to_datetime(Timestamp::now()).date());
        assert!(
            text.len() <= LONGEST && read(self, &text).is_some(),
            "Navis: the table of `{model}` starts its filter `{name}` with `{text}`, which the filter can't be set to"
        );
    }

    /// `chosen` as the address writes it.
    pub(crate) fn write(&self, chosen: &Chosen) -> String {
        match (chosen, &self.shape) {
            (Chosen::Kind(chosen), FilterShape::Kind(kind)) => kind.write(chosen.as_ref()),
            (Chosen::Flag(flag), _) => if *flag { "yes" } else { "no" }.to_owned(),
            (Chosen::Records(keys) | Chosen::Kinds(keys), _) => keys.join(","),
            (Chosen::AtLeast(count), _) => count.to_string(),
            (Chosen::Kind(_), _) => String::new(),
        }
    }
}

impl Starts {
    /// What `filter` starts with on the day `today`, as a form would send it.
    fn text(&self, filter: &FilterSpec, today: Date) -> String {
        let range = match self {
            Self::Values(values) => return values.join(","),
            Self::Range(range) => range(today),
        };
        // Money kept in cents is asked for in whole units.
        let cents = match &filter.shape {
            FilterShape::Kind(kind) => kind.kind::<MinorMoneyKind>(),
            _ => None,
        };
        let digits = cents.map(|kind| Formats::new("en").currency_digits(kind.currency.code()));
        let end = |end: Option<String>| {
            let end = end.unwrap_or_default();
            match (digits, end.parse::<i128>()) {
                (Some(digits), Ok(amount)) => crate::form::in_whole_units(amount, digits),
                _ => end,
            }
        };
        format!("{}..{}", end(range.0), end(range.1))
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
                } else if kept.matches(',').count() + 1 >= MOST_VALUES {
                    kept.to_owned()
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
    match &filter.shape {
        FilterShape::Kind(kind) => kind.read(text).map(Chosen::Kind),
        FilterShape::Records => {
            let keys = listed(text);
            (!keys.is_empty()).then_some(Chosen::Records(keys))
        }
        FilterShape::Kinds => {
            let Some(FilterRelation::Morph { parses, .. }) = &filter.relation else {
                return None;
            };
            let mut kinds = listed(text);
            kinds.retain(|kind| parses(kind));
            (!kinds.is_empty()).then_some(Chosen::Kinds(kinds))
        }
        FilterShape::Has => match text {
            "yes" | "1" | "true" => Some(Chosen::Flag(true)),
            "no" | "0" | "false" => Some(Chosen::Flag(false)),
            _ => None,
        },
        // At least none is every row: no filter.
        FilterShape::AtLeast => text.parse::<u64>().ok().filter(|count| *count > 0).map(Chosen::AtLeast),
    }
}

/// The values `text` lists, each once, as many as a filter by records keeps.
fn listed(text: &str) -> Vec<String> {
    let mut values: Vec<String> = Vec::new();
    for part in text.split(',').map(str::trim) {
        if !part.is_empty() && !values.iter().any(|value| value == part) && values.len() < MOST_RECORDS {
            values.push(part.to_owned());
        }
    }
    values
}

/// The condition a row must meet for `filter` set to `chosen`. A relation's filter has none
/// here: its condition reads the related resource's records.
pub(crate) fn condition(filter: &FilterSpec, chosen: &Chosen, cx: &FilterContext<'_>) -> Option<Condition> {
    match (&filter.shape, chosen) {
        (FilterShape::Kind(kind), Chosen::Kind(chosen)) => kind.condition(col(filter.name), chosen.as_ref(), cx),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use laravel::time::civil::Date;

    use super::{Chosen, FilterShape, FilterSpec, MOST_VALUES, Starts, raw, read};
    use crate::allowed::Rules;
    use crate::kind::{
        ChoiceFilter, DateRangeFilter, Filters, MinorMoneyKind, NumberRangeFilter, TextFilter, YesNoFilter,
        in_minor_units,
    };

    fn spec(shape: FilterShape) -> FilterSpec {
        FilterSpec {
            name: "x",
            shape,
            values: None,
            plain_number: false,
            debounce: None,
            starts: None,
            relation: None,
            rules: Rules::default(),
        }
    }

    /// What `text` sets the filter to, as the address writes it back.
    fn reads(shape: FilterShape, text: &str) -> Option<String> {
        let filter = spec(shape);
        read(&filter, text).map(|chosen| filter.write(&chosen))
    }

    fn choice() -> FilterShape {
        FilterShape::Kind(Filters::new::<_, ()>(ChoiceFilter {
            values: vec!["active", "draft", "archived"],
        }))
    }

    fn dates() -> FilterShape {
        FilterShape::Kind(Filters::new::<_, laravel::time::civil::Date>(DateRangeFilter {
            moments: false,
        }))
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
    fn the_address_gives_a_filter_only_so_many_values() {
        let query = vec!["status=x"; MOST_VALUES + 50].join("&");
        let pairs = raw(Some(&query));
        assert_eq!(pairs.len(), 1);
        assert_eq!(pairs[0].1.split(',').count(), MOST_VALUES);
    }

    #[test]
    fn values_a_filter_does_not_know_are_left_out() {
        assert_eq!(
            reads(choice(), "archived,nope,active,active").as_deref(),
            Some("active,archived")
        );
        assert_eq!(reads(choice(), "nope"), None);
        let yes_no = || FilterShape::Kind(Filters::new::<_, bool>(YesNoFilter));
        assert_eq!(reads(yes_no(), "maybe"), None);
        assert_eq!(reads(yes_no(), "1").as_deref(), Some("yes"));
        assert_eq!(reads(dates(), "2026-13-01..x"), None);
        assert_eq!(reads(dates(), "2026-01-01..soon").as_deref(), Some("2026-01-01.."));
        let numbers = FilterShape::Kind(Filters::new::<_, i64>(NumberRangeFilter { whole: true }));
        assert_eq!(reads(numbers, "..12,5").as_deref(), Some("..12,5"));
        assert_eq!(
            reads(FilterShape::Kind(Filters::new::<_, String>(TextFilter)), "  "),
            None
        );
        assert_eq!(reads(FilterShape::Records, " 7, 3,,7 ").as_deref(), Some("7,3"));
        assert_eq!(reads(FilterShape::Records, ","), None);
        assert!(matches!(read(&spec(FilterShape::Has), "no"), Some(Chosen::Flag(false))));
        assert!(matches!(
            read(&spec(FilterShape::AtLeast), " 3 "),
            Some(Chosen::AtLeast(3))
        ));
        assert!(read(&spec(FilterShape::AtLeast), "0").is_none());
        assert!(read(&spec(FilterShape::AtLeast), "-2").is_none());
        assert!(read(&spec(FilterShape::AtLeast), "two").is_none());
    }

    #[test]
    fn a_chosen_value_writes_back_as_it_reads() {
        let written = reads(dates(), "2026-01-01..").unwrap();
        assert_eq!(written, "2026-01-01..");
        assert_eq!(reads(dates(), &written).as_deref(), Some("2026-01-01.."));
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

    /// Checks at start a filter of this shape that starts with these values.
    fn starting(shape: FilterShape, values: &[&str]) {
        let mut filter = spec(shape);
        filter.starts = Some(Starts::Values(values.iter().map(|value| (*value).to_owned()).collect()));
        filter.check_starts("Order");
    }

    #[test]
    fn a_filter_opens_with_what_it_starts_with_as_the_address_writes_it() {
        let mut filter = spec(choice());
        let day = Date::constant(2026, 3, 11);
        assert_eq!(filter.opens_with(day), None);
        filter.starts = Some(Starts::Values(vec!["archived".to_owned(), "active".to_owned()]));
        filter.check_starts("Order");
        assert_eq!(filter.opens_with(day).as_deref(), Some("active,archived"));
        let mut filter = spec(FilterShape::Kind(Filters::new::<_, i64>(MinorMoneyKind::new(
            crate::Currency::JPY,
        ))));
        filter.starts = Some(Starts::Range(Arc::new(|_| (None, Some("500".to_owned())))));
        filter.check_starts("Order");
        assert_eq!(filter.opens_with(day).as_deref(), Some("..500"), "yen have no cents");
    }

    #[test]
    #[should_panic(
        expected = "the table of `Order` starts its filter `x` with `paid`, which the filter can't be set to"
    )]
    fn a_value_the_filter_does_not_know_stops_the_start() {
        starting(choice(), &["paid"]);
    }

    #[test]
    #[should_panic(expected = "starts its filter `x` with 2 values, but it is set to one")]
    fn two_values_of_a_text_stop_the_start() {
        starting(
            FilterShape::Kind(Filters::new::<_, String>(TextFilter)),
            &["sea", "air"],
        );
    }

    #[test]
    #[should_panic(expected = "starts its filter `x` with a value, but it asks for a range; use `.default_range(..)`")]
    fn a_value_of_a_range_stops_the_start() {
        starting(dates(), &["2026-03-11"]);
    }
}

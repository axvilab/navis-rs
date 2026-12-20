//! Filter kinds: what a table's filter asks for, how it reads the address and narrows the list.

use std::any::Any;
use std::borrow::Cow;
use std::sync::Arc;

use laravel::db::{Condition, Expr, Value};
use laravel::time::civil::Date;
use laravel::time::tz::TimeZone;
use laravel::time::{SignedDuration, Timestamp};

use super::{MinorMoneyKind, MoneyKind};
use crate::format::Formats;
use crate::i18n::I18n;
use crate::value::{Dated, Numerical, Textual, WholeNumber};
use crate::{Currency, resource};

/// What a table's filter of a column of `T` asks for: how it reads what it is set to from the
/// list's address, writes it back, narrows the list's query, and draws its form and chip.
///
/// `T` is the column's type, as the model declares it: `impl<T: navis::WholeNumber>
/// FilterKind<T> for LowStock` filters only columns of whole numbers, and on a column of another
/// type `.kind(LowStock)` doesn't compile. The panel's own filters are kinds too:
/// [`ChoiceFilter`], [`YesNoFilter`], [`DateRangeFilter`], [`NumberRangeFilter`],
/// [`TextFilter`], and [`MoneyKind`] and [`MinorMoneyKind`] for money.
///
/// A filter's state lives in the address, one readable pair a filter (`?stock=low`), so a list
/// can be bookmarked and works without the script. Its condition joins the list's one query.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't filter a column of `{T}`",
    label = "not a filter kind for a column of `{T}`",
    note = "a filter kind filters the types its `impl FilterKind<T>` names, such as `impl<T: navis::WholeNumber> FilterKind<T> for LowStock`; pick a kind for this column's type, or a column of a type the kind filters"
)]
pub trait FilterKind<T>: Send + Sync + 'static {
    /// What the filter is set to.
    type Chosen: Send + Sync + 'static;

    /// What the address's text sets the filter to; `None` when it sets nothing the kind
    /// understands, which leaves the list unfiltered by it. The two ends of a range arrive
    /// joined, `from..to`, however the form sent them.
    fn read(&self, text: &str) -> Option<Self::Chosen>;

    /// `chosen` as the address writes it, which [`read`](Self::read) reads back.
    fn write(&self, chosen: &Self::Chosen) -> String;

    /// What a row's `column` must meet: added to the list's one query. `None` keeps every row.
    fn condition(&self, column: Expr, chosen: &Self::Chosen, cx: &FilterContext<'_>) -> Option<Condition>;

    /// The form the filter is set with, showing what it is set to now.
    fn control(&self, chosen: Option<&Self::Chosen>, cx: &FilterContext<'_>) -> FilterControl;

    /// What the filter's chip says it is set to, in the reader's language.
    fn chip(&self, chosen: &Self::Chosen, cx: &FilterContext<'_>) -> String;
}

/// What a row's value must meet for a filter, as values rather than a query: what the filter's
/// condition asks of the column. A [`TableData`](crate::TableData) gets it from
/// [`TableAsk::filter`](crate::TableAsk::filter), in the column's own type:
///
/// ```ignore
/// match ask.filter(Trace::status) {
///     Some(FilterValue::Between { from, to }) => { /* from <= status <= to, an end left out is open */ }
///     _ => {}
/// }
/// ```
#[derive(Clone, Debug, PartialEq)]
pub enum FilterValue<T> {
    /// One of these values.
    OneOf(Vec<T>),
    /// This flag.
    Is(bool),
    /// Between the ends, both included; an end left out is open, and at least one is set.
    Between { from: Option<T>, to: Option<T> },
    /// Text that holds this.
    Contains(String),
}

/// A filter kind that also says what it keeps as values, a [`FilterValue`], so it filters the
/// rows of a [`TableData`](crate::TableData) too, which have no query for its
/// [`condition`](FilterKind::condition). Every built-in filter kind is one.
///
/// ```ignore
/// impl<T: navis::WholeNumber> RowFilterKind<T> for LowStock {
///     fn value(&self, chosen: &bool, _: &FilterContext<'_>) -> Option<FilterValue<Value<'static>>> {
///         chosen.then(|| FilterValue::Between { from: None, to: Some(Value::from(self.few)) })
///     }
/// }
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` filters only through a query, which a table of `TableData` doesn't have",
    label = "not a `RowFilterKind<{T}>`",
    note = "a table of the application's own rows filters with a kind that says what it keeps as values: implement `navis::kind::RowFilterKind<T>` for it, or filter with a built-in kind"
)]
pub trait RowFilterKind<T>: FilterKind<T> {
    /// What a row's value must meet when the filter is set to `chosen`: the same rows its
    /// [`condition`](FilterKind::condition) keeps. `None` keeps every row.
    fn value(&self, chosen: &Self::Chosen, cx: &FilterContext<'_>) -> Option<FilterValue<Value<'static>>>;
}

/// A filter kind's [`RowFilterKind::value`], whatever the type it was checked against.
pub(crate) type ValueOf = fn(&dyn Any, &dyn Any, &FilterContext<'_>) -> Option<FilterValue<Value<'static>>>;

/// `kind`, a `K`, tells what it keeps for `chosen` as it does for a column of `T`.
pub(crate) fn value_as<K: RowFilterKind<T>, T>(
    kind: &dyn Any,
    chosen: &dyn Any,
    cx: &FilterContext<'_>,
) -> Option<FilterValue<Value<'static>>> {
    kind.downcast_ref::<K>()?.value(chosen.downcast_ref::<K::Chosen>()?, cx)
}

/// What a filter kind knows when it narrows a list or draws its form: the reader's language and
/// the panel's clock and time zone. Its methods write values as the panel does.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct FilterContext<'a> {
    pub(crate) lang: &'a str,
    pub(crate) i18n: &'a I18n,
    pub(crate) formats: &'a Formats,
    pub(crate) zone: &'a TimeZone,
    pub(crate) now: Timestamp,
}

impl FilterContext<'_> {
    /// The reader's language, such as `en` or `uk`.
    pub const fn lang(&self) -> &str {
        self.lang
    }

    /// `text` in the reader's language, from the application's translations.
    pub fn text(&self, text: &str) -> String {
        self.i18n.get(self.lang, text, &[])
    }

    /// An amount of money in the currency's own decimals: `$2,061.50`.
    pub fn money(&self, amount: f64, currency: Currency) -> String {
        self.formats.money(amount, currency.code())
    }

    /// A number with this many decimals: `12,480`.
    pub fn number(&self, value: f64, decimals: u8) -> String {
        self.formats.number(value, decimals)
    }

    /// A date: `Jan 5, 2026`.
    pub fn date(&self, date: Date) -> String {
        self.formats.date(date)
    }

    /// The time zone the panel shows moments in, whose days a range of dates counts.
    pub const fn zone(&self) -> &TimeZone {
        self.zone
    }

    /// The moment the page is drawn.
    pub const fn now(&self) -> Timestamp {
        self.now
    }
}

/// The form a filter is set with: values to tick, yes or no, a range, or a box to type in.
/// The panel draws it; a kind only says which and what it holds.
///
/// ```
/// use navis::kind::FilterControl;
///
/// let control = FilterControl::choices([("low", "Few left"), ("out", "None left")]).ticked(["low"]);
/// ```
#[derive(Clone, Debug)]
pub struct FilterControl {
    pub(crate) shape: ControlShape,
    pub(crate) prefix: Option<String>,
    pub(crate) suffix: Option<String>,
}

#[derive(Clone, Debug)]
pub(crate) enum ControlShape {
    /// Values to tick, each with its label; a select with search when there are many.
    Choices {
        choices: Vec<(String, String)>,
        ticked: Vec<String>,
    },
    YesNo(Option<bool>),
    Range {
        of: RangeOf,
        from: String,
        to: String,
    },
    Text(String),
}

/// What the two boxes of a range take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RangeOf {
    Number,
    /// Dates, each box with the calendar beside it.
    Date,
}

impl FilterControl {
    const fn of(shape: ControlShape) -> Self {
        Self {
            shape,
            prefix: None,
            suffix: None,
        }
    }

    /// Values to tick, as the address writes each and its label; a select with search when
    /// there are many. The address writes several ticked joined by commas.
    pub fn choices<V: Into<String>, L: Into<String>>(choices: impl IntoIterator<Item = (V, L)>) -> Self {
        Self::of(ControlShape::Choices {
            choices: choices
                .into_iter()
                .map(|(value, label)| (value.into(), label.into()))
                .collect(),
            ticked: Vec::new(),
        })
    }

    /// The values of [`choices`](Self::choices) ticked now.
    #[must_use]
    pub fn ticked<V: AsRef<str>>(mut self, values: impl IntoIterator<Item = V>) -> Self {
        if let ControlShape::Choices { ticked, .. } = &mut self.shape {
            *ticked = values.into_iter().map(|value| value.as_ref().to_owned()).collect();
        }
        self
    }

    /// Any, yes or no; the address writes `yes` and `no`. `chosen` is what it is set to now.
    pub const fn yes_no(chosen: Option<bool>) -> Self {
        Self::of(ControlShape::YesNo(chosen))
    }

    /// Two boxes, from and to; the address writes `from..to`, either end may be empty.
    pub const fn range(of: RangeOf) -> Self {
        Self::of(ControlShape::Range {
            of,
            from: String::new(),
            to: String::new(),
        })
    }

    /// What the boxes of a [`range`](Self::range) hold now, as the address writes each end.
    #[must_use]
    pub fn between(mut self, from: Option<String>, to: Option<String>) -> Self {
        if let ControlShape::Range {
            from: kept_from,
            to: kept_to,
            ..
        } = &mut self.shape
        {
            *kept_from = from.unwrap_or_default();
            *kept_to = to.unwrap_or_default();
        }
        self
    }

    /// A box to type in, holding `typed`; it applies once typing pauses.
    pub fn text(typed: impl Into<String>) -> Self {
        Self::of(ControlShape::Text(typed.into()))
    }

    /// What a range's or a text's boxes show before what is typed, such as a currency's code.
    #[must_use]
    pub fn prefix(mut self, text: impl Into<String>) -> Self {
        self.prefix = Some(text.into()).filter(|text| !text.is_empty());
        self
    }

    /// What a range's or a text's boxes show after what is typed, such as a unit.
    #[must_use]
    pub fn suffix(mut self, text: impl Into<String>) -> Self {
        self.suffix = Some(text.into()).filter(|text| !text.is_empty());
        self
    }
}

/// A filter kind as a table keeps it, whatever the type it was checked against. What it is set
/// to is kept the same way, once a request.
#[derive(Clone)]
pub(crate) struct Filters {
    kind: Arc<dyn Any + Send + Sync>,
    read: fn(&dyn Any, &str) -> Option<Arc<dyn Any + Send + Sync>>,
    write: fn(&dyn Any, &dyn Any) -> String,
    condition: fn(&dyn Any, Expr, &dyn Any, &FilterContext<'_>) -> Option<Condition>,
    control: fn(&dyn Any, Option<&dyn Any>, &FilterContext<'_>) -> FilterControl,
    chip: fn(&dyn Any, &dyn Any, &FilterContext<'_>) -> String,
    /// What it keeps as values, when it says: a [`RowFilterKind`].
    value: Option<ValueOf>,
}

fn read_as<K: FilterKind<T>, T>(kind: &dyn Any, text: &str) -> Option<Arc<dyn Any + Send + Sync>> {
    let chosen = kind.downcast_ref::<K>()?.read(text)?;
    Some(Arc::new(chosen))
}

fn write_as<K: FilterKind<T>, T>(kind: &dyn Any, chosen: &dyn Any) -> String {
    match (kind.downcast_ref::<K>(), chosen.downcast_ref::<K::Chosen>()) {
        (Some(kind), Some(chosen)) => kind.write(chosen),
        _ => String::new(),
    }
}

fn condition_as<K: FilterKind<T>, T>(
    kind: &dyn Any,
    column: Expr,
    chosen: &dyn Any,
    cx: &FilterContext<'_>,
) -> Option<Condition> {
    kind.downcast_ref::<K>()?
        .condition(column, chosen.downcast_ref::<K::Chosen>()?, cx)
}

fn control_as<K: FilterKind<T>, T>(kind: &dyn Any, chosen: Option<&dyn Any>, cx: &FilterContext<'_>) -> FilterControl {
    let chosen = chosen.and_then(|chosen| chosen.downcast_ref::<K::Chosen>());
    kind.downcast_ref::<K>()
        .map_or_else(|| FilterControl::text(""), |kind| kind.control(chosen, cx))
}

fn chip_as<K: FilterKind<T>, T>(kind: &dyn Any, chosen: &dyn Any, cx: &FilterContext<'_>) -> String {
    match (kind.downcast_ref::<K>(), chosen.downcast_ref::<K::Chosen>()) {
        (Some(kind), Some(chosen)) => kind.chip(chosen, cx),
        _ => String::new(),
    }
}

impl Filters {
    pub(crate) fn new<K: FilterKind<T>, T>(kind: K) -> Self {
        Self {
            kind: Arc::new(kind),
            read: read_as::<K, T>,
            write: write_as::<K, T>,
            condition: condition_as::<K, T>,
            control: control_as::<K, T>,
            chip: chip_as::<K, T>,
            value: None,
        }
    }

    /// A kind that also says what it keeps as values.
    pub(crate) fn portable<K: RowFilterKind<T>, T>(kind: K) -> Self {
        Self::new::<K, T>(kind).valued(Some(value_as::<K, T>))
    }

    /// The same kind, saying what it keeps as values through `value`.
    pub(crate) fn valued(mut self, value: Option<ValueOf>) -> Self {
        if value.is_some() {
            self.value = value;
        }
        self
    }

    /// Whether it says what it keeps as values.
    pub(crate) const fn is_portable(&self) -> bool {
        self.value.is_some()
    }

    /// What a row's value must meet when the kind is set to `chosen`; none for a kind that only
    /// writes a query, or one set to keep every row.
    pub(crate) fn value(&self, chosen: &dyn Any, cx: &FilterContext<'_>) -> Option<FilterValue<Value<'static>>> {
        (self.value?)(self.kind.as_ref(), chosen, cx)
    }

    /// The kind itself, when it is `K`.
    pub(crate) fn kind<K: 'static>(&self) -> Option<&K> {
        self.kind.downcast_ref()
    }

    pub(crate) fn read(&self, text: &str) -> Option<Arc<dyn Any + Send + Sync>> {
        (self.read)(self.kind.as_ref(), text)
    }

    pub(crate) fn write(&self, chosen: &dyn Any) -> String {
        (self.write)(self.kind.as_ref(), chosen)
    }

    pub(crate) fn condition(&self, column: Expr, chosen: &dyn Any, cx: &FilterContext<'_>) -> Option<Condition> {
        (self.condition)(self.kind.as_ref(), column, chosen, cx)
    }

    pub(crate) fn control(&self, chosen: Option<&dyn Any>, cx: &FilterContext<'_>) -> FilterControl {
        (self.control)(self.kind.as_ref(), chosen, cx)
    }

    pub(crate) fn chip(&self, chosen: &dyn Any, cx: &FilterContext<'_>) -> String {
        (self.chip)(self.kind.as_ref(), chosen, cx)
    }
}

impl std::fmt::Debug for Filters {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Filters")
    }
}

/// Any of an enum's values, as the database keeps them: the filter of a column of an enum.
#[derive(Clone, Debug)]
pub struct ChoiceFilter {
    pub(crate) values: Vec<&'static str>,
}

impl<T> FilterKind<T> for ChoiceFilter {
    /// The values ticked, in the enum's order.
    type Chosen = Vec<&'static str>;

    fn read(&self, text: &str) -> Option<Vec<&'static str>> {
        let mut chosen: Vec<&'static str> = Vec::new();
        for part in text.split(',') {
            if let Some(value) = self.values.iter().find(|value| **value == part.trim())
                && !chosen.contains(value)
            {
                chosen.push(value);
            }
        }
        // In the enum's own order, so one choice has one address.
        chosen.sort_by_key(|value| self.values.iter().position(|known| known == value));
        (!chosen.is_empty()).then_some(chosen)
    }

    fn write(&self, chosen: &Vec<&'static str>) -> String {
        chosen.join(",")
    }

    fn condition(&self, column: Expr, chosen: &Vec<&'static str>, _: &FilterContext<'_>) -> Option<Condition> {
        Some(column.is_in(chosen.iter().map(|value| (*value).to_owned()).collect::<Vec<_>>()))
    }

    fn control(&self, chosen: Option<&Vec<&'static str>>, cx: &FilterContext<'_>) -> FilterControl {
        FilterControl::choices(self.values.iter().map(|value| (*value, words(value, cx))))
            .ticked(chosen.into_iter().flatten())
    }

    fn chip(&self, chosen: &Vec<&'static str>, cx: &FilterContext<'_>) -> String {
        chosen
            .iter()
            .map(|value| words(value, cx))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl<T> RowFilterKind<T> for ChoiceFilter {
    fn value(&self, chosen: &Vec<&'static str>, _: &FilterContext<'_>) -> Option<FilterValue<Value<'static>>> {
        let values = chosen
            .iter()
            .map(|value| Value::Text(Some(Cow::Borrowed(*value))))
            .collect();
        Some(FilterValue::OneOf(values))
    }
}

/// An enum's value in words, translated.
fn words(value: &str, cx: &FilterContext<'_>) -> String {
    cx.text(&resource::words(value))
}

/// Yes or no: the filter of a column of `bool`.
#[derive(Clone, Copy, Debug, Default)]
pub struct YesNoFilter;

impl YesNoFilter {
    fn flag(text: &str) -> Option<bool> {
        match text {
            "yes" | "1" | "true" => Some(true),
            "no" | "0" | "false" => Some(false),
            _ => None,
        }
    }
}

macro_rules! yes_no {
    ($($type:ty),*) => {$(
        impl FilterKind<$type> for YesNoFilter {
            type Chosen = bool;

            fn read(&self, text: &str) -> Option<bool> {
                Self::flag(text)
            }

            fn write(&self, chosen: &bool) -> String {
                if *chosen { "yes" } else { "no" }.to_owned()
            }

            fn condition(&self, column: Expr, chosen: &bool, _: &FilterContext<'_>) -> Option<Condition> {
                Some(column.eq(*chosen))
            }

            fn control(&self, chosen: Option<&bool>, _: &FilterContext<'_>) -> FilterControl {
                FilterControl::yes_no(chosen.copied())
            }

            fn chip(&self, chosen: &bool, cx: &FilterContext<'_>) -> String {
                cx.text(if *chosen { "Yes" } else { "No" })
            }
        }

        impl RowFilterKind<$type> for YesNoFilter {
            fn value(&self, chosen: &bool, _: &FilterContext<'_>) -> Option<FilterValue<Value<'static>>> {
                Some(FilterValue::Is(*chosen))
            }
        }
    )*};
}

yes_no!(bool, Option<bool>);

/// Words the text contains: the filter of a column of text.
#[derive(Clone, Copy, Debug, Default)]
pub struct TextFilter;

impl<T: Textual> FilterKind<T> for TextFilter {
    type Chosen = String;

    fn read(&self, text: &str) -> Option<String> {
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }

    fn write(&self, chosen: &String) -> String {
        chosen.clone()
    }

    fn condition(&self, column: Expr, chosen: &String, _: &FilterContext<'_>) -> Option<Condition> {
        Some(column.contains(chosen.as_str()))
    }

    fn control(&self, chosen: Option<&String>, _: &FilterContext<'_>) -> FilterControl {
        FilterControl::text(chosen.cloned().unwrap_or_default())
    }

    fn chip(&self, chosen: &String, _: &FilterContext<'_>) -> String {
        format!("“{chosen}”")
    }
}

impl<T: Textual> RowFilterKind<T> for TextFilter {
    fn value(&self, chosen: &String, _: &FilterContext<'_>) -> Option<FilterValue<Value<'static>>> {
        Some(FilterValue::Contains(chosen.clone()))
    }
}

/// The ends of a range the address sets; either may be open.
type Ends<T> = (Option<T>, Option<T>);

/// The ends of `text`, `from..to` (or one value for both), each kept when `fits` says it may be.
fn read_ends<T>(text: &str, fits: impl Fn(&str) -> Option<T>) -> Option<Ends<T>> {
    let text = text.trim();
    let (from, to) = text.split_once("..").unwrap_or((text, text));
    let end = |part: &str| Some(part.trim()).filter(|part| !part.is_empty()).and_then(&fits);
    let (from, to) = (end(from), end(to));
    (from.is_some() || to.is_some()).then_some((from, to))
}

fn write_ends<T: std::fmt::Display>((from, to): &Ends<T>) -> String {
    let end = |end: &Option<T>| end.as_ref().map(ToString::to_string).unwrap_or_default();
    format!("{}..{}", end(from), end(to))
}

/// What a range's chip says: one value, both ends, or the open one.
fn ends_chip<T: PartialEq>((from, to): &Ends<T>, shown: impl Fn(&T) -> String, cx: &FilterContext<'_>) -> String {
    match (from, to) {
        (Some(from), Some(to)) if from == to => shown(from),
        (Some(from), Some(to)) => format!("{} – {}", shown(from), shown(to)),
        (Some(from), None) => cx.i18n.get(cx.lang, "From :value", &[("value", shown(from))]),
        (None, Some(to)) => cx.i18n.get(cx.lang, "Up to :value", &[("value", shown(to))]),
        (None, None) => String::new(),
    }
}

/// `column` between the ends, each end's condition made by `bound` (`true` for the start).
fn between<T>(ends: &Ends<T>, bound: impl Fn(&T, bool) -> Option<Condition>) -> Option<Condition> {
    let ends: Vec<Condition> = [(ends.0.as_ref(), true), (ends.1.as_ref(), false)]
        .into_iter()
        .filter_map(|(end, from)| bound(end?, from))
        .collect();
    (!ends.is_empty()).then(|| laravel::db::all(ends))
}

/// The ends as values, each made by `bound` (`true` for the start), as [`between`] makes their
/// conditions.
fn between_values<T>(
    ends: &Ends<T>,
    bound: impl Fn(&T, bool) -> Option<Value<'static>>,
) -> Option<FilterValue<Value<'static>>> {
    let from = ends.0.as_ref().and_then(|end| bound(end, true));
    let to = ends.1.as_ref().and_then(|end| bound(end, false));
    (from.is_some() || to.is_some()).then_some(FilterValue::Between { from, to })
}

/// The first moment of `date` on the panel's clock.
fn start_of(date: Date, cx: &FilterContext<'_>) -> Option<Timestamp> {
    cx.zone.to_timestamp(date.at(0, 0, 0, 0)).ok()
}

/// A range of days: the filter of a column of dates or moments, moments counted by the days on
/// the panel's clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct DateRangeFilter {
    pub(crate) moments: bool,
}

impl<T: Dated> FilterKind<T> for DateRangeFilter {
    type Chosen = Ends<Date>;

    fn read(&self, text: &str) -> Option<Ends<Date>> {
        read_ends(text, |end| end.parse().ok())
    }

    fn write(&self, chosen: &Ends<Date>) -> String {
        write_ends(chosen)
    }

    fn condition(&self, column: Expr, chosen: &Ends<Date>, cx: &FilterContext<'_>) -> Option<Condition> {
        if !self.moments {
            return between(chosen, |date, from| {
                Some(if from {
                    column.clone().ge(*date)
                } else {
                    column.clone().le(*date)
                })
            });
        }
        // From the first moment of the first day to the first moment after the last.
        between(chosen, |date, from| {
            if from {
                Some(column.clone().ge(start_of(*date, cx)?))
            } else {
                Some(column.clone().lt(start_of(date.tomorrow().ok()?, cx)?))
            }
        })
    }

    fn control(&self, chosen: Option<&Ends<Date>>, _: &FilterContext<'_>) -> FilterControl {
        let (from, to) = chosen.cloned().unwrap_or_default();
        FilterControl::range(RangeOf::Date).between(from.map(|d| d.to_string()), to.map(|d| d.to_string()))
    }

    fn chip(&self, chosen: &Ends<Date>, cx: &FilterContext<'_>) -> String {
        ends_chip(chosen, |date| cx.date(*date), cx)
    }
}

impl<T: Dated> RowFilterKind<T> for DateRangeFilter {
    fn value(&self, chosen: &Ends<Date>, cx: &FilterContext<'_>) -> Option<FilterValue<Value<'static>>> {
        if !self.moments {
            return between_values(chosen, |date, _| Some(Value::Date(Some(*date))));
        }
        // From the first moment of the first day to the last before the day after the last.
        between_values(chosen, |date, from| {
            let moment = if from {
                start_of(*date, cx)?
            } else {
                start_of(date.tomorrow().ok()?, cx)?
                    .checked_sub(SignedDuration::from_nanos(1))
                    .ok()?
            };
            Some(Value::Timestamp(Some(moment)))
        })
    }
}

/// A range of numbers: the filter of a column of numbers.
#[derive(Clone, Copy, Debug, Default)]
pub struct NumberRangeFilter {
    pub(crate) whole: bool,
}

/// Ends of numbers as typed, kept as typed so the address and the boxes show them so.
fn read_numbers(text: &str) -> Option<Ends<String>> {
    read_ends(text, |end| number(end).map(|_| end.to_owned()))
}

/// A number's ends in the reader's language.
fn number_chip(chosen: &Ends<String>, shown: impl Fn(f64) -> String, cx: &FilterContext<'_>) -> String {
    ends_chip(chosen, |end| number(end).map_or_else(|| end.clone(), &shown), cx)
}

fn number_control(chosen: Option<&Ends<String>>) -> FilterControl {
    let (from, to) = chosen.cloned().unwrap_or_default();
    FilterControl::range(RangeOf::Number).between(from, to)
}

impl<T: Numerical> FilterKind<T> for NumberRangeFilter {
    type Chosen = Ends<String>;

    fn read(&self, text: &str) -> Option<Ends<String>> {
        read_numbers(text)
    }

    fn write(&self, chosen: &Ends<String>) -> String {
        write_ends(chosen)
    }

    fn condition(&self, column: Expr, chosen: &Ends<String>, _: &FilterContext<'_>) -> Option<Condition> {
        between(chosen, |end, from| {
            Some(compare(column.clone(), number(end)?, self.whole, from))
        })
    }

    fn control(&self, chosen: Option<&Ends<String>>, _: &FilterContext<'_>) -> FilterControl {
        number_control(chosen)
    }

    fn chip(&self, chosen: &Ends<String>, cx: &FilterContext<'_>) -> String {
        number_chip(chosen, |number| cx.formats.number_between(number, 0, 2), cx)
    }
}

impl<T: Numerical> RowFilterKind<T> for NumberRangeFilter {
    fn value(&self, chosen: &Ends<String>, _: &FilterContext<'_>) -> Option<FilterValue<Value<'static>>> {
        between_values(chosen, |end, from| Some(bound(number(end)?, self.whole, from)))
    }
}

/// A range of amounts typed in the currency's whole units, its code beside the boxes.
impl<T: Numerical> FilterKind<T> for MoneyKind {
    type Chosen = Ends<String>;

    fn read(&self, text: &str) -> Option<Ends<String>> {
        read_numbers(text)
    }

    fn write(&self, chosen: &Ends<String>) -> String {
        write_ends(chosen)
    }

    fn condition(&self, column: Expr, chosen: &Ends<String>, _: &FilterContext<'_>) -> Option<Condition> {
        between(chosen, |end, from| {
            Some(compare(column.clone(), number(end)?, false, from))
        })
    }

    fn control(&self, chosen: Option<&Ends<String>>, cx: &FilterContext<'_>) -> FilterControl {
        money_control(chosen, self.currency, cx)
    }

    fn chip(&self, chosen: &Ends<String>, cx: &FilterContext<'_>) -> String {
        number_chip(chosen, |amount| cx.money(amount, self.currency), cx)
    }
}

impl<T: Numerical> RowFilterKind<T> for MoneyKind {
    fn value(&self, chosen: &Ends<String>, _: &FilterContext<'_>) -> Option<FilterValue<Value<'static>>> {
        between_values(chosen, |end, from| Some(bound(number(end)?, false, from)))
    }
}

/// A range of amounts typed in whole units, of a column kept in the currency's smallest unit:
/// 19.99 is 1999 cents exactly, never read through a float.
impl<T: WholeNumber> FilterKind<T> for MinorMoneyKind {
    type Chosen = Ends<String>;

    fn read(&self, text: &str) -> Option<Ends<String>> {
        read_numbers(text)
    }

    fn write(&self, chosen: &Ends<String>) -> String {
        write_ends(chosen)
    }

    fn condition(&self, column: Expr, chosen: &Ends<String>, cx: &FilterContext<'_>) -> Option<Condition> {
        let digits = cx.formats.currency_digits(self.currency.code());
        between(chosen, |end, from| {
            let bound = in_minor_units(end, digits, from)?;
            Some(if from {
                column.clone().ge(bound)
            } else {
                column.clone().le(bound)
            })
        })
    }

    fn control(&self, chosen: Option<&Ends<String>>, cx: &FilterContext<'_>) -> FilterControl {
        money_control(chosen, self.currency, cx)
    }

    fn chip(&self, chosen: &Ends<String>, cx: &FilterContext<'_>) -> String {
        number_chip(chosen, |amount| cx.money(amount, self.currency), cx)
    }
}

impl<T: WholeNumber> RowFilterKind<T> for MinorMoneyKind {
    fn value(&self, chosen: &Ends<String>, cx: &FilterContext<'_>) -> Option<FilterValue<Value<'static>>> {
        let digits = cx.formats.currency_digits(self.currency.code());
        between_values(chosen, |end, from| {
            Some(Value::BigInteger(Some(in_minor_units(end, digits, from)?)))
        })
    }
}

fn money_control(chosen: Option<&Ends<String>>, currency: Currency, cx: &FilterContext<'_>) -> FilterControl {
    let (before, after) = cx.formats.currency_affixes(currency.code());
    number_control(chosen).prefix(before).suffix(after)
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

/// `column >= number` or `column <= number`; a column of whole numbers takes whole ends.
fn compare(column: Expr, number: f64, whole: bool, from: bool) -> Condition {
    let end = bound(number, whole, from);
    if from { column.ge(end) } else { column.le(end) }
}

/// The end `number` as a column is compared with it; a column of whole numbers takes whole ends.
fn bound(number: f64, whole: bool, from: bool) -> Value<'static> {
    if !whole {
        return Value::Double(Some(number));
    }
    // Whole numbers between the ends: from 2.5 means from 3, to 2.5 means to 2.
    let end = if from { number.ceil() } else { number.floor() };
    // Ends a column can hold: any number past `i64` holds no row anyway.
    #[allow(clippy::cast_possible_truncation)]
    let end = end.clamp(i64::MIN as f64, i64::MAX as f64) as i64;
    Value::BigInteger(Some(end))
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

#[cfg(test)]
mod tests {
    use laravel::time::civil::date;

    use super::*;
    use crate::language::Language;

    /// What `kind`, set by the address's `text`, keeps of a column of `T`.
    fn value_of<K: RowFilterKind<T>, T>(kind: &K, text: &str) -> Option<FilterValue<Value<'static>>> {
        let i18n = I18n::new(&[Language::En], &[]).unwrap();
        let formats = Formats::new("en");
        let zone = TimeZone::get("Europe/Kyiv").unwrap();
        let cx = FilterContext {
            lang: "en",
            i18n: &i18n,
            formats: &formats,
            zone: &zone,
            now: Timestamp::UNIX_EPOCH,
        };
        kind.value(&kind.read(text)?, &cx)
    }

    fn between(from: Option<Value<'static>>, to: Option<Value<'static>>) -> Option<FilterValue<Value<'static>>> {
        Some(FilterValue::Between { from, to })
    }

    fn text(value: &'static str) -> Value<'static> {
        Value::Text(Some(Cow::Borrowed(value)))
    }

    #[test]
    fn choices_are_the_values_ticked_in_the_enums_order() {
        let kind = ChoiceFilter {
            values: vec!["draft", "active", "archived"],
        };
        assert_eq!(
            value_of::<_, String>(&kind, "archived,draft,unknown"),
            Some(FilterValue::OneOf(vec![text("draft"), text("archived")]))
        );
        assert_eq!(value_of::<_, String>(&kind, "unknown"), None);
    }

    #[test]
    fn yes_or_no_is_the_flag_and_text_what_it_holds() {
        assert_eq!(value_of::<_, bool>(&YesNoFilter, "no"), Some(FilterValue::Is(false)));
        assert_eq!(
            value_of::<_, Option<bool>>(&YesNoFilter, "yes"),
            Some(FilterValue::Is(true))
        );
        assert_eq!(
            value_of::<_, String>(&TextFilter, "  blue  "),
            Some(FilterValue::Contains("blue".to_owned()))
        );
    }

    #[test]
    fn dates_are_the_days_themselves() {
        let kind = DateRangeFilter { moments: false };
        assert_eq!(
            value_of::<_, Date>(&kind, "2026-01-05..2026-01-07"),
            between(
                Some(Value::Date(Some(date(2026, 1, 5)))),
                Some(Value::Date(Some(date(2026, 1, 7))))
            )
        );
        assert_eq!(
            value_of::<_, Date>(&kind, "..2026-01-07"),
            between(None, Some(Value::Date(Some(date(2026, 1, 7)))))
        );
    }

    #[test]
    fn moments_span_the_whole_days_on_the_panels_clock() {
        let kind = DateRangeFilter { moments: true };
        let moment = |text: &str| Some(Value::Timestamp(Some(text.parse().unwrap())));
        // Kyiv is two hours ahead of UTC in January.
        assert_eq!(
            value_of::<_, Timestamp>(&kind, "2026-01-05"),
            between(moment("2026-01-04T22:00:00Z"), moment("2026-01-05T21:59:59.999999999Z"))
        );
    }

    #[test]
    fn number_ranges_keep_whole_ends_for_whole_numbers() {
        assert_eq!(
            value_of::<_, i64>(&NumberRangeFilter { whole: true }, "2.5..7.5"),
            between(Some(Value::BigInteger(Some(3))), Some(Value::BigInteger(Some(7))))
        );
        assert_eq!(
            value_of::<_, f64>(&NumberRangeFilter { whole: false }, "2,5.."),
            between(Some(Value::Double(Some(2.5))), None)
        );
        assert_eq!(value_of::<_, i64>(&NumberRangeFilter { whole: true }, "..x"), None);
    }

    #[test]
    fn money_ranges_are_amounts_or_the_smallest_units() {
        assert_eq!(
            value_of::<_, f64>(&MoneyKind::new(Currency::USD), "10..20.5"),
            between(Some(Value::Double(Some(10.0))), Some(Value::Double(Some(20.5))))
        );
        assert_eq!(
            value_of::<_, i64>(&MinorMoneyKind::new(Currency::USD), "19.99..1.005"),
            between(Some(Value::BigInteger(Some(1999))), Some(Value::BigInteger(Some(100))))
        );
    }
}

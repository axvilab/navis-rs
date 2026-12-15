//! A chart of the application's rows: [`Chart`], and the types that say at compile time what a
//! chart still needs and what it can't take.
//!
//! [`Lines`], [`Bars`] and [`Slices`] are the kinds of a chart, [`NoSeries`] and [`OnSeries`]
//! whether it has numbers to draw yet. They are markers, nothing at run time: an application
//! names one only when a function of its own gives a chart back, `-> Chart<Month, Bars>`.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::marker::PhantomData;

use laravel::view::minijinja::{Error, ErrorKind, State, value::Value as TemplateValue};
use serde::Deserialize;

use super::*;
use crate::format::Formats;
use crate::{Currency, Numerical};

/// The application's rows drawn as lines, bars or a donut, with the same numbers as a table
/// under it:
///
/// ```
/// use navis::block::{Block, Chart};
/// use navis::{Color, Currency};
///
/// struct Month {
///     name: String,
///     paid: f64,
///     refunded: f64,
/// }
///
/// # let months = vec![Month { name: "May".into(), paid: 120.0, refunded: 8.5 }];
/// let sales = Chart::bar("Sales", months, |month| month.name.clone())
///     .series("Paid", |month| month.paid)
///     .series("Refunded", |month| month.refunded)
///     .color(Color::Danger)
///     .stacked()
///     .money(Currency::USD);
/// # let _ = Block::from(sales);
/// ```
///
/// `K` is its kind, [`Lines`], [`Bars`] or [`Slices`], and `S` whether it has a series yet: a
/// chart with none isn't a block of a page.
///
/// Numbers are written in the reader's language: as they are, with up to two decimals, or as
/// [`money`](Self::money) and [`numeric`](Self::numeric) say. A row's number may be an
/// `Option`: a line breaks where it is `None`.
#[must_use]
pub struct Chart<T, K, S = OnSeries>(
    pub(super) Block,
    Vec<T>,
    /// The kind and whether it has a series: markers, nothing at run time.
    PhantomData<fn() -> (K, S)>,
);

/// A line for each series: [`Chart::line`].
pub struct Lines;

/// A group of bars for each row: [`Chart::bar`].
pub struct Bars;

/// A ring cut into a slice for each row: [`Chart::donut`].
pub struct Slices;

/// A chart that has no numbers yet, as [`Chart::line`], [`Chart::bar`] and [`Chart::donut`]
/// start it.
pub struct NoSeries;

/// A chart with a series: one a page takes.
pub struct OnSeries;

/// A chart that has numbers to draw: the state a page takes a chart in.
#[diagnostic::on_unimplemented(
    message = "a chart needs its numbers, `.series(..)`, but this one is `{Self}`",
    label = "a chart without `.series(..)`",
    note = "say what it draws of each row: `Chart::bar(\"Sales\", months, |month| month.name.clone()).series(\"Paid\", |month| month.paid)`"
)]
pub trait HasSeries {}

#[diagnostic::do_not_recommend]
impl HasSeries for OnSeries {}

/// A kind of chart that takes a series when it is in the state `S`: lines and bars any number of
/// them, a donut one.
#[diagnostic::on_unimplemented(
    message = "a donut shows one series, but this one has its `.series(..)` already",
    label = "a second `.series(..)`",
    note = "a slice is one number of a row; to compare several, draw them as `Chart::bar(..)`"
)]
pub trait TakesSeries<S> {}

#[diagnostic::do_not_recommend]
impl<S> TakesSeries<S> for Lines {}
#[diagnostic::do_not_recommend]
impl<S> TakesSeries<S> for Bars {}
#[diagnostic::do_not_recommend]
impl TakesSeries<NoSeries> for Slices {}

/// A kind of chart whose series have a colour each: lines and bars.
#[diagnostic::on_unimplemented(
    message = "a donut's series has no colour of its own",
    label = "`.color(..)` on a donut",
    note = "each slice takes its own colour of the panel's palette, so they are told apart; `.color(..)` follows a series of `Chart::line(..)` or `Chart::bar(..)`"
)]
pub trait TakesSeriesColor {}

#[diagnostic::do_not_recommend]
impl TakesSeriesColor for Lines {}
#[diagnostic::do_not_recommend]
impl TakesSeriesColor for Bars {}

impl<T> Chart<T, Lines> {
    /// A line for each series over `rows`, left to right in their order: how a number goes over
    /// time. `label` is a row's name under the chart.
    pub fn line<L: Into<String>>(
        heading: impl Into<String>,
        rows: impl IntoIterator<Item = T>,
        label: impl Fn(&T) -> L,
    ) -> Chart<T, Lines, NoSeries> {
        Chart::of("line", heading.into(), rows, label)
    }
}

impl<T> Chart<T, Bars> {
    /// A bar for each series of each row: numbers to compare. `label` is a row's name under
    /// the chart.
    pub fn bar<L: Into<String>>(
        heading: impl Into<String>,
        rows: impl IntoIterator<Item = T>,
        label: impl Fn(&T) -> L,
    ) -> Chart<T, Bars, NoSeries> {
        Chart::of("bar", heading.into(), rows, label)
    }
}

impl<T> Chart<T, Slices> {
    /// A ring with a slice for each row: parts of a whole, best of two to six. `label` is a
    /// slice's name. It takes one series. A number below zero has no slice; the table under the
    /// chart shows it.
    pub fn donut<L: Into<String>>(
        heading: impl Into<String>,
        rows: impl IntoIterator<Item = T>,
        label: impl Fn(&T) -> L,
    ) -> Chart<T, Slices, NoSeries> {
        Chart::of("donut", heading.into(), rows, label)
    }
}

impl<T, K> Chart<T, K, NoSeries> {
    fn of<L: Into<String>>(
        kind: &str,
        heading: String,
        rows: impl IntoIterator<Item = T>,
        label: impl Fn(&T) -> L,
    ) -> Self {
        let rows: Vec<T> = rows.into_iter().collect();
        let labels: Vec<String> = rows.iter().map(|row| label(row).into()).collect();
        let mut block = Block::new("chart");
        block.set("kind", kind);
        block.set("heading", heading);
        block.set("labels", labels);
        block.set("series", Value::Array(Vec::new()));
        Self(block, rows, PhantomData)
    }
}

impl<T, K, S> Chart<T, K, S> {
    /// The numbers of one line, of one set of bars or of the donut's slices: what they are, and
    /// the number of a row. A chart tells up to eight series apart by colour.
    pub fn series<V: Numerical + Serialize>(
        mut self,
        label: impl Into<String>,
        number: impl Fn(&T) -> V,
    ) -> Chart<T, K, OnSeries>
    where
        K: TakesSeries<S>,
    {
        let values: Vec<Option<f64>> = self.1.iter().map(|row| number_of(number(row))).collect();
        let series = serde_json::json!({ "label": label.into(), "values": values });
        if let Some(Value::Array(all)) = self.0.props.get_mut("series") {
            all.push(series);
        }
        Chart(self.0, self.1, PhantomData)
    }

    /// Its numbers are money in `currency`, such as [`Currency::USD`], in whole units:
    /// `|month| month.paid_cents as f64 / 100.0` for an amount kept in cents.
    pub fn money(mut self, currency: Currency) -> Self {
        self.0.set("currency", currency.code());
        self
    }

    /// Its numbers are written with exactly this many decimals.
    pub fn numeric(mut self, decimals: u8) -> Self {
        self.0.set("decimals", decimals);
        self
    }
}

impl<T, K> Chart<T, K, OnSeries> {
    /// The colour of the series named last, when it means something: `Success` for what was
    /// paid. A series without one takes the next of the panel's palette.
    pub fn color(mut self, color: Color) -> Self
    where
        K: TakesSeriesColor,
    {
        if let Some(Value::Array(all)) = self.0.props.get_mut("series")
            && let Some(Value::Object(last)) = all.last_mut()
        {
            last.insert("color".into(), Value::from(color.as_str()));
        }
        self
    }
}

impl<T, S> Chart<T, Bars, S> {
    /// The bars of a row stand on each other, so the column is their sum.
    pub fn stacked(mut self) -> Self {
        self.0.set("stacked", true);
        self
    }
}

impl<T, K, S: HasSeries> From<Chart<T, K, S>> for Block {
    fn from(chart: Chart<T, K, S>) -> Self {
        chart.0
    }
}

/// `value` as the chart draws it; nothing for an empty one and for one that isn't finite. Some
/// numbers, a `Decimal` among them, are written as text.
pub(super) fn number_of(value: impl Serialize) -> Option<f64> {
    let number = match serde_json::to_value(value).ok()? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    };
    number.filter(|number| number.is_finite())
}

/// What a chart's block keeps, as the template has it.
#[derive(Deserialize)]
struct Drawn {
    kind: String,
    heading: String,
    labels: Vec<String>,
    series: Vec<Series>,
    #[serde(default)]
    stacked: bool,
    currency: Option<String>,
    decimals: Option<u8>,
}

#[derive(Deserialize)]
struct Series {
    label: String,
    values: Vec<Option<f64>>,
    color: Option<String>,
}

/// `navis_chart(props)` in a template: what the block's markup is made of, its numbers written
/// in the language of the request. `drawing` is the JSON the script draws from, `rows` the table.
pub(crate) fn chart_function(state: &State<'_, '_>, props: &TemplateValue) -> Result<TemplateValue, Error> {
    let drawn: Drawn = serde_json::to_value(props)
        .and_then(serde_json::from_value)
        .map_err(|error| Error::new(ErrorKind::InvalidOperation, format!("Navis: not a chart: {error}")))?;
    let mut view = drawn.view(&Formats::new(&crate::i18n::request_language()));
    // Two charts of one name on a page keep apart.
    let id = drawn.id();
    let seen = state
        .get_temp(&id)
        .and_then(|seen| i64::try_from(seen).ok())
        .unwrap_or(0)
        + 1;
    state.set_temp(&id, TemplateValue::from(seen));
    view["id"] = Value::from(if seen == 1 { id } else { format!("{id}-{seen}") });
    Ok(TemplateValue::from_serialize(view))
}

impl Drawn {
    /// The same for the same chart with new numbers, so the script knows it when it comes again.
    fn id(&self) -> String {
        let mut hasher = DefaultHasher::new();
        (&self.kind, &self.heading).hash(&mut hasher);
        for series in &self.series {
            series.label.hash(&mut hasher);
        }
        format!("nv-chart-{:08x}", hasher.finish() & 0xffff_ffff)
    }

    fn view(&self, formats: &Formats) -> Value {
        let shown: Vec<Vec<String>> = self
            .series
            .iter()
            .map(|series| series.values.iter().map(|value| self.shown(*value, formats)).collect())
            .collect();
        let rows: Vec<Value> = self
            .labels
            .iter()
            .enumerate()
            .map(|(at, label)| {
                let values: Vec<&String> = shown.iter().filter_map(|series| series.get(at)).collect();
                serde_json::json!({ "label": label, "values": values })
            })
            .collect();
        let series: Vec<Value> = self
            .series
            .iter()
            .zip(&shown)
            .map(|(series, shown)| {
                serde_json::json!({
                    "label": series.label,
                    "values": series.values,
                    "shown": shown,
                    "color": series.color,
                })
            })
            .collect();
        let drawing = serde_json::json!({
            "kind": self.kind,
            "labels": self.labels,
            "series": series,
            "stacked": self.stacked,
            "decimals": self.decimals,
            "money": self.currency.as_deref().map(|currency| money_pattern(formats, currency)),
        });
        serde_json::json!({
            "drawing": drawing.to_string(),
            "empty": !self.draws(),
            "columns": self.series.iter().map(|series| &series.label).collect::<Vec<_>>(),
            "rows": rows,
        })
    }

    /// Whether there is anything to draw: a row, and for a donut a part of the whole.
    fn draws(&self) -> bool {
        let mut values = self.series.iter().flat_map(|series| &series.values).flatten();
        match self.kind.as_str() {
            "donut" => values.any(|value| *value > 0.0),
            _ => values.next().is_some(),
        }
    }

    /// A number as the chart's tips and its table write it.
    fn shown(&self, value: Option<f64>, formats: &Formats) -> String {
        let Some(value) = value else {
            return "—".to_owned();
        };
        match (&self.currency, self.decimals) {
            (Some(currency), decimals) => formats.money_with_decimals(value, currency, decimals),
            (None, Some(decimals)) => formats.number(value, decimals),
            (None, None) => formats.number_between(value, 0, 2),
        }
    }
}

/// How the language writes an amount of `currency`, for the script to write the numbers along
/// the chart's side by: one unit above and below zero, `$1` and `-$1`, and the decimals.
fn money_pattern(formats: &Formats, currency: &str) -> Value {
    serde_json::json!({
        "currency": currency,
        "above": formats.money_with_decimals(1.0, currency, Some(0)),
        "below": formats.money_with_decimals(-1.0, currency, Some(0)),
        "decimals": formats.currency_digits(currency),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(block: impl Into<Block>) -> Drawn {
        serde_json::from_value(Value::Object(block.into().props)).unwrap()
    }

    #[test]
    fn numbers_of_every_type_are_drawn() {
        assert_eq!(number_of(3_u8), Some(3.0));
        assert_eq!(number_of(-2.5_f64), Some(-2.5));
        assert_eq!(number_of(Some(7_i64)), Some(7.0));
        assert_eq!(number_of(None::<i64>), None);
        assert_eq!(number_of(f64::NAN), None);
        assert_eq!(
            number_of("12.50".parse::<laravel::numeric::Decimal>().unwrap()),
            Some(12.5)
        );
    }

    #[test]
    fn numbers_are_written_as_the_chart_says() {
        let rows = [1_234.5, -2.0];
        let chart = || Chart::line("Sales", rows, |_| "a").series("Paid", |value| *value);
        let en = Formats::new("en");
        let written = |chart: Chart<f64, Lines>, formats: &Formats| -> Vec<String> {
            let drawn = drawn(chart);
            drawn.series[0]
                .values
                .iter()
                .map(|value| drawn.shown(*value, formats))
                .collect()
        };
        assert_eq!(written(chart(), &en), ["1,234.5", "-2"]);
        assert_eq!(written(chart().numeric(2), &en), ["1,234.50", "-2.00"]);
        assert_eq!(written(chart().money(Currency::USD), &en), ["$1,234.50", "-$2.00"]);
        assert_eq!(written(chart().money(Currency::USD).numeric(0), &en), ["$1,234", "-$2"]);
        assert_eq!(written(chart(), &Formats::new("de")), ["1.234,5", "-2"]);
    }

    #[test]
    fn a_chart_without_anything_to_draw_is_empty() {
        let none: [f64; 0] = [];
        assert!(!drawn(Chart::bar("Sales", none, |_| "a").series("Paid", |value| *value)).draws());
        assert!(drawn(Chart::bar("Sales", [0.0], |_| "a").series("Paid", |value| *value)).draws());
        assert!(!drawn(Chart::donut("Sales", [0.0, -1.0], |_| "a").series("Paid", |value| *value)).draws());
    }

    #[test]
    fn a_chart_keeps_its_id_with_new_numbers() {
        let id = |value: f64| drawn(Chart::bar("Sales", [value], |_| "a").series("Paid", |value| *value)).id();
        assert_eq!(id(1.0), id(2.0));
        let other = drawn(Chart::bar("Refunds", [1.0], |_| "a").series("Paid", |value| *value)).id();
        assert_ne!(id(1.0), other);
    }
}

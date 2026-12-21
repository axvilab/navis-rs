//! Bars on a line of time, one under another: Waterfall and its Bar.

use std::time::Duration;

use laravel::view::minijinja::{Error, ErrorKind, Value as TemplateValue};
use serde::Deserialize;

use super::*;
use crate::format::Formats;

/// Bars on a line of time, one under another, each where it began and as long as it took: the
/// steps of an import, a deploy, the work of one request.
///
/// ```ignore
/// Waterfall::new(Duration::from_millis(1840))
///     .bar(Bar::new("Read the file", Duration::ZERO, Duration::from_millis(220)))
///     .bar(
///         Bar::new("Insert rows", Duration::from_millis(220), Duration::from_millis(1490))
///             .depth(1)
///             .badge(Badge::new("×48")),
///     )
/// ```
///
/// Each row says its times in words, so it reads without the bars, without the script and to a
/// screen reader; the bars and the line of time under them are drawn by the stylesheet.
#[derive(Clone, Debug)]
#[must_use]
pub struct Waterfall(pub(super) Block);

impl Waterfall {
    /// A waterfall of `total`, the length of the line of time, with no bars yet.
    pub fn new(total: Duration) -> Self {
        let mut block = Block::new("waterfall");
        block.set("total", micros(total));
        block.set("bars", Value::Array(Vec::new()));
        Self(block)
    }

    /// A bar, under the ones before it.
    pub fn bar(mut self, bar: Bar) -> Self {
        self.0.push("bars", Value::Object(bar.0));
        self
    }
}

/// One bar of a [`Waterfall`]: what it is, when it began and how long it took, counted from the
/// waterfall's start.
#[derive(Clone, Debug)]
#[must_use]
pub struct Bar(Map<String, Value>);

impl Bar {
    conditional!();

    /// A bar named `label` that began `start` after the waterfall's start and took `took`.
    pub fn new(label: impl Into<String>, start: Duration, took: Duration) -> Self {
        let mut bar = Map::new();
        bar.insert("label".into(), Value::from(label.into()));
        bar.insert("start".into(), Value::from(micros(start)));
        bar.insert("took".into(), Value::from(micros(took)));
        bar.insert("depth".into(), Value::from(0));
        bar.insert("color".into(), Value::from(Color::Info.as_str()));
        Self(bar)
    }

    /// How deep it is among the others: `1` for a step of the bar above it, `2` for a step of
    /// that one. Its name moves in by as much.
    pub fn depth(mut self, depth: u8) -> Self {
        self.0.insert("depth".into(), Value::from(depth));
        self
    }

    /// Its colour; informational blue by default, so a plain step never reads as an error in a
    /// panel whose accent is red.
    pub fn color(mut self, color: Color) -> Self {
        self.0.insert("color".into(), Value::from(color.as_str()));
        self
    }

    /// Where a click on its name leads.
    pub fn link(mut self, url: impl Into<String>) -> Self {
        if let Some(url) = crate::url::link_address(url.into()) {
            self.0.insert("link".into(), Value::from(url));
        }
        self
    }

    /// A badge beside its name, such as `Badge::new("×48")` for a row that stands for many.
    pub fn badge(mut self, badge: Badge) -> Self {
        self.0
            .insert("badge".into(), serde_json::to_value(badge.0).unwrap_or_default());
        self
    }

    /// Marks it as the one picked among the others, such as the step whose details the page
    /// shows: it stands out, and a screen reader hears it as the current one.
    pub fn selected(mut self) -> Self {
        self.0.insert("selected".into(), Value::from(true));
        self
    }

    /// A line under its name, such as the query it ran.
    pub fn note(mut self, text: impl Into<String>) -> Self {
        self.0.insert("note".into(), Value::from(text.into()));
        self
    }
}

/// A length of time in whole microseconds, as the block keeps it.
fn micros(time: Duration) -> u64 {
    u64::try_from(time.as_micros()).unwrap_or(u64::MAX)
}

/// What the block keeps, as the template has it.
#[derive(Deserialize)]
struct Kept {
    total: u64,
    bars: Vec<KeptBar>,
}

#[derive(Deserialize)]
struct KeptBar {
    label: String,
    start: u64,
    took: u64,
}

/// `label` in pieces that each end where a line may break: after `/`, `?`, `&` and `·`, as an
/// address or a route reads. The template puts a `<wbr>` between them, so a long address breaks
/// between its parts, not inside a word.
fn breakable(label: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut from = 0;
    for (at, character) in label.char_indices() {
        if matches!(character, '/' | '?' | '&' | '·') {
            let end = at + character.len_utf8();
            parts.push(&label[from..end]);
            from = end;
        }
    }
    if from < label.len() {
        parts.push(&label[from..]);
    }
    parts
}

/// `navis_waterfall(props)` in a template: where each bar stands on the line, as shares of it,
/// its times in the reader's language, and the marks of the line under the bars.
pub(crate) fn waterfall_function(props: &TemplateValue) -> Result<TemplateValue, Error> {
    let kept: Kept = serde_json::to_value(props)
        .and_then(serde_json::from_value)
        .map_err(|error| Error::new(ErrorKind::InvalidOperation, format!("Navis: not a waterfall: {error}")))?;
    Ok(TemplateValue::from_serialize(
        kept.view(&Formats::new(&crate::i18n::request_language())),
    ))
}

impl Kept {
    fn view(&self, formats: &Formats) -> Value {
        let share = |time: u64| {
            if self.total == 0 {
                0.0
            } else {
                (time as f64 / self.total as f64 * 100.0).clamp(0.0, 100.0)
            }
        };
        let bars: Vec<Value> = self
            .bars
            .iter()
            .map(|bar| {
                let start = share(bar.start);
                let width = share(bar.start.saturating_add(bar.took)) - start;
                serde_json::json!({
                    "label": breakable(&bar.label),
                    "start": time_of(bar.start, formats),
                    "took": time_of(bar.took, formats),
                    "place": format!("--nv-bar-start: {start:.2}%; --nv-bar-width: {width:.2}%;"),
                })
            })
            .collect();
        let marks: Vec<Value> = (0..=4u64)
            .map(|quarter| {
                serde_json::json!({
                    "time": time_of(self.total.saturating_mul(quarter) / 4, formats),
                    "at": format!("--nv-mark-at: {}%;", quarter * 25),
                })
            })
            .collect();
        serde_json::json!({ "bars": bars, "marks": marks })
    }
}

/// A length of time as a number and the unit it is counted in, `ms`, `s` or `min`, which the
/// template words in the reader's language.
fn time_of(micros: u64, formats: &Formats) -> Value {
    let millis = micros as f64 / 1000.0;
    let (amount, unit) = if millis < 1000.0 {
        (
            formats.number_between(millis, 0, if millis < 10.0 { 1 } else { 0 }),
            "ms",
        )
    } else if millis < 60_000.0 {
        (formats.number_between(millis / 1000.0, 0, 2), "s")
    } else {
        (formats.number_between(millis / 60_000.0, 0, 1), "min")
    };
    serde_json::json!({ "amount": amount, "unit": unit })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_stand_on_shares_of_the_line_and_never_leave_it() {
        let kept = Kept {
            total: 2_000_000,
            bars: vec![
                KeptBar {
                    label: String::new(),
                    start: 500_000,
                    took: 250_000,
                },
                KeptBar {
                    label: String::new(),
                    start: 1_900_000,
                    took: 900_000,
                },
            ],
        };
        let view = kept.view(&Formats::new("en"));
        assert_eq!(
            view["bars"][0]["place"],
            "--nv-bar-start: 25.00%; --nv-bar-width: 12.50%;"
        );
        assert_eq!(
            view["bars"][1]["place"],
            "--nv-bar-start: 95.00%; --nv-bar-width: 5.00%;"
        );
        assert_eq!(
            view["bars"][0]["took"],
            serde_json::json!({ "amount": "250", "unit": "ms" })
        );
        assert_eq!(
            view["marks"][2]["time"],
            serde_json::json!({ "amount": "1", "unit": "s" })
        );
        assert_eq!(view["marks"][4]["time"]["amount"], "2");
    }

    #[test]
    fn a_label_breaks_after_the_parts_of_an_address() {
        assert_eq!(
            breakable("GET /api/orders?page=2&sort=-id"),
            ["GET /", "api/", "orders?", "page=2&", "sort=-id"]
        );
        assert_eq!(breakable("storefront · checkout"), ["storefront ·", " checkout"]);
        assert_eq!(breakable("plain words"), ["plain words"]);
        assert_eq!(breakable("ends/"), ["ends/"]);
        assert!(breakable("").is_empty());
    }

    #[test]
    fn the_last_mark_is_the_whole_line_however_short() {
        let formats = Formats::new("en");
        let kept = Kept {
            total: 7,
            bars: Vec::new(),
        };
        let view = kept.view(&formats);
        assert_eq!(view["marks"][4]["time"], time_of(7, &formats));
        assert_eq!(view["marks"][2]["time"], time_of(3, &formats));
    }

    #[test]
    fn times_are_counted_in_the_unit_that_reads_best() {
        let formats = Formats::new("en");
        assert_eq!(time_of(420, &formats)["amount"], "0.4");
        assert_eq!(
            time_of(1_250_000, &formats),
            serde_json::json!({ "amount": "1.25", "unit": "s" })
        );
        assert_eq!(
            time_of(150_000_000, &formats),
            serde_json::json!({ "amount": "2.5", "unit": "min" })
        );
    }

    #[test]
    fn a_line_of_no_time_keeps_its_bars_at_the_start() {
        let kept = Kept {
            total: 0,
            bars: vec![KeptBar {
                label: String::new(),
                start: 10,
                took: 10,
            }],
        };
        let view = kept.view(&Formats::new("en"));
        assert_eq!(
            view["bars"][0]["place"],
            "--nv-bar-start: 0.00%; --nv-bar-width: 0.00%;"
        );
    }
}

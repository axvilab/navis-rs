//! How much of something is done, as a bar: Progress.

use laravel::queue::Batch;
use laravel::view::minijinja::{Error, ErrorKind, Value as TemplateValue};
use serde::Deserialize;

use super::*;
use crate::Numerical;
use crate::format::Formats;

/// How much of something is done: a label, "340 / 1,200" and a bar.
///
/// ```ignore
/// Progress::new("Packed", packed, orders)
/// Progress::of("Sent", &batch)
/// ```
///
/// In a [`Live`] block with `.refresh(..)` it moves by itself.
#[derive(Clone, Debug)]
#[must_use]
pub struct Progress(pub(super) Block);

impl Progress {
    /// `done` of `total`, any two numbers.
    pub fn new(label: impl Into<String>, done: impl Numerical + Serialize, total: impl Numerical + Serialize) -> Self {
        let mut block = Block::new("progress");
        block.set("label", label.into());
        block.set("done", super::chart::number_of(done));
        block.set("total", super::chart::number_of(total));
        Self(block)
    }

    /// How far a batch of the framework's queue is, the jobs that failed in red after those that
    /// are done. A batch that was cancelled says so instead.
    pub fn of(label: impl Into<String>, batch: &Batch) -> Self {
        let mut progress = Self::new(label, batch.processed_jobs(), batch.total_jobs());
        progress.0.set("failed", batch.failed_jobs());
        // A cancelled batch counts the jobs it skips as done, so it can't say how many were.
        if batch.is_cancelled() {
            let ended = if batch.has_failures() { "failed" } else { "stopped" };
            progress.0.set("ended", ended);
        }
        progress
    }
}

/// What the block keeps, or a notice that follows a batch; one nobody asked about yet has no
/// numbers.
#[derive(Deserialize)]
struct Counts {
    done: Option<f64>,
    total: Option<f64>,
    #[serde(default)]
    failed: f64,
}

/// `navis_progress(props)` in a template: what the bar's markup is made of, its numbers written
/// in the language of the request.
pub(crate) fn progress_function(props: &TemplateValue) -> Result<TemplateValue, Error> {
    let counts: Counts = serde_json::to_value(props)
        .and_then(serde_json::from_value)
        .map_err(|error| Error::new(ErrorKind::InvalidOperation, format!("Navis: not a progress: {error}")))?;
    Ok(TemplateValue::from_serialize(
        counts.view(&Formats::new(&crate::i18n::request_language())),
    ))
}

impl Counts {
    fn view(&self, formats: &Formats) -> Value {
        let (Some(done), Some(total)) = (self.done, self.total) else {
            return serde_json::json!({ "known": false, "done_width": "0%", "failed_width": "0%" });
        };
        let shown = |number: f64| formats.number_between(number, 0, 2);
        let share = |part: f64| {
            if total > 0.0 {
                (part / total * 100.0).clamp(0.0, 100.0)
            } else {
                0.0
            }
        };
        let (done_share, failed_share) = (share(done), share(self.failed));
        serde_json::json!({
            "known": true,
            "done": shown(done),
            "total": shown(total),
            "failed": (self.failed > 0.0).then(|| shown(self.failed)),
            // A bar of nothing still has an end, or a screen reader takes it for half full.
            "max": (if total > 0.0 { total } else { 1.0 }).to_string(),
            "value": done.clamp(0.0, total.max(0.0)).to_string(),
            "done_width": format!("{done_share:.2}%"),
            "failed_width": format!("{:.2}%", failed_share.min(100.0 - done_share)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(done: f64, failed: f64, total: f64, lang: &str) -> Value {
        let counts = Counts {
            done: Some(done),
            total: Some(total),
            failed,
        };
        counts.view(&Formats::new(lang))
    }

    #[test]
    fn the_bar_never_leaves_its_box() {
        let half = view(600.0, 60.0, 1200.0, "en");
        assert_eq!(
            (&half["done_width"], &half["failed_width"]),
            (&"50.00%".into(), &"5.00%".into())
        );
        assert_eq!((&half["total"], &half["failed"]), (&"1,200".into(), &"60".into()));
        let over = view(15.0, 2.0, 10.0, "en");
        assert_eq!(
            (&over["done_width"], &over["failed_width"]),
            (&"100.00%".into(), &"0.00%".into())
        );
        assert_eq!(over["value"], "10");
        let nothing = view(0.0, 0.0, 0.0, "en");
        assert_eq!(
            (&nothing["done_width"], &nothing["max"]),
            (&"0.00%".into(), &"1".into())
        );
        assert_eq!(nothing["failed"], Value::Null);
    }
}

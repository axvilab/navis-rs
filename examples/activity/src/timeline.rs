//! A block of the plugin's own: Rust outside, a template, a stylesheet and a script inside.

use laravel::view::data;
use navis::block::{Block, Template};
use serde::Serialize;

/// One thing that happened.
#[derive(Clone, Debug, Serialize)]
pub struct Change {
    pub what: String,
    pub by: String,
}

/// What happened, the latest first. The script folds what is older than the first few; without
/// it everything shows.
#[must_use]
pub struct Timeline(Template);

impl Timeline {
    pub fn new(changes: impl IntoIterator<Item = Change>) -> Self {
        let changes: Vec<Change> = changes.into_iter().collect();
        Self(
            Template::new("navis-activity::timeline", data! { changes })
                .stylesheet("navis-activity", "timeline.css")
                .script("navis-activity", "timeline.js"),
        )
    }
}

impl From<Timeline> for Block {
    fn from(timeline: Timeline) -> Self {
        timeline.0.into()
    }
}

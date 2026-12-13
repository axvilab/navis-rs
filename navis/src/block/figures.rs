//! Blocks that show figures and progress: Stat with its Trend and sparkline, Detail and Steps.

use super::*;

/// Which way a figure went: `Trend::up("12%")`, `Trend::down("3")`, `Trend::flat()`. Its colour
/// is the figure's own: more returns going up is bad news, `.color(Color::Danger)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trend {
    direction: &'static str,
    text: String,
}

impl Trend {
    /// Up by this much.
    pub fn up(text: impl Into<String>) -> Self {
        Self {
            direction: "trending-up",
            text: text.into(),
        }
    }

    /// Down by this much.
    pub fn down(text: impl Into<String>) -> Self {
        Self {
            direction: "trending-down",
            text: text.into(),
        }
    }

    /// No change.
    #[must_use]
    pub fn flat() -> Self {
        Self {
            direction: "move-right",
            text: String::new(),
        }
    }
}

/// A figure: its label, its value, and how it is doing.
#[derive(Clone, Debug)]
#[must_use]
pub struct Stat(pub(super) Block);

impl Stat {
    /// A figure: `Stat::new("Orders", 128)`.
    pub fn new(label: impl Into<String>, value: impl std::fmt::Display) -> Self {
        let mut block = Block::new("stat");
        block.set("label", label.into());
        block.set("value", value.to_string());
        Self(block)
    }

    /// A line under the value.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.0.set("description", text.into());
        self
    }

    /// Which way it went, with an arrow, before the description.
    pub fn trend(mut self, trend: Trend) -> Self {
        self.0.set("trend_icon", trend.direction);
        self.0.set("trend", trend.text);
        self
    }

    /// The colour of its trend, description and line: what the change means.
    pub fn color(mut self, color: Color) -> Self {
        self.0.set("color", color.as_str());
        self
    }

    /// An icon beside its label.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.0.set("icon", icon.name());
        self
    }

    /// A small line of its recent values, oldest first, drawn on the server.
    pub fn sparkline(mut self, values: impl IntoIterator<Item = f64>) -> Self {
        let values: Vec<f64> = values.into_iter().filter(|value| value.is_finite()).collect();
        if let Some((line, area)) = sparkline(&values) {
            self.0.set("line", line);
            self.0.set("area", area);
        }
        self
    }

    /// Where a click on it leads.
    pub fn link(mut self, url: impl Into<String>) -> Self {
        self.0.set("link", url.into());
        self
    }

    /// How big its value is.
    pub fn size(mut self, size: Size) -> Self {
        self.0.set("size", size.as_str());
        self
    }
}

/// The path of a small chart of `values` in a 100 by 24 box, and the area under it; `None` for
/// fewer than two values.
fn sparkline(values: &[f64]) -> Option<(String, String)> {
    if values.len() < 2 {
        return None;
    }
    let (low, high) = values
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
            (low.min(*value), high.max(*value))
        });
    let range = if high > low { high - low } else { 1.0 };
    #[allow(clippy::cast_precision_loss, reason = "a chart of a few dozen points")]
    let step = 100.0 / (values.len() - 1) as f64;
    let points: Vec<String> = values
        .iter()
        .enumerate()
        .map(|(at, value)| {
            #[allow(clippy::cast_precision_loss, reason = "a chart of a few dozen points")]
            let x = at as f64 * step;
            let y = 22.0 - (value - low) / range * 20.0;
            format!("{x:.1},{y:.1}")
        })
        .collect();
    let line = format!("M{}", points.join(" L"));
    let area = format!("{line} L100,24 L0,24 Z");
    Some((line, area))
}

/// A detail: a name and its value, as a record's page shows them: `Detail::new("Email", "olena@example.com")`
/// or `Detail::new("Status", Badge::new("Paid").color(Color::Success))`.
#[derive(Clone, Debug)]
#[must_use]
pub struct Detail(pub(super) Block);

impl Detail {
    /// The value `value` under the name `label`; text or any block.
    pub fn new(label: impl Into<String>, value: impl Into<Block>) -> Self {
        let mut block = Block::new("entry");
        block.set("label", label.into());
        block.set("label_position", "above");
        block.children.push(value.into());
        Self(block)
    }

    /// Where its name sits: above its value, beside it, or hidden from the eye.
    pub fn label_position(mut self, position: LabelPosition) -> Self {
        self.0.set("label_position", position.as_str());
        self
    }

    /// A small note beside its name.
    pub fn hint(mut self, text: impl Into<String>) -> Self {
        self.0.set("hint", text.into());
        self
    }

    /// A line under its value.
    pub fn helper(mut self, text: impl Into<String>) -> Self {
        self.0.set("helper", text.into());
        self
    }

    /// A line under its value.
    #[deprecated(since = "0.4.0", note = "use `.helper(..)`")]
    pub fn description(self, text: impl Into<String>) -> Self {
        self.helper(text)
    }

    /// A button beside it that copies its text, when its value is text.
    pub fn copyable(mut self) -> Self {
        if let Some(text) = self.text() {
            self.0.set("copy", text);
        }
        self
    }

    /// A button beside it that copies its text, when `copy` is true and its value is text.
    #[deprecated(since = "0.4.0", note = "use `.copyable()`")]
    pub fn copy(self, copy: bool) -> Self {
        if copy { self.copyable() } else { self }
    }

    /// Where a click on its value leads.
    pub fn link(mut self, url: impl Into<String>) -> Self {
        self.0.set("link", url.into());
        self
    }

    /// What it shows when its value is empty text; a dash by default.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.0.set("placeholder", text.into());
        self
    }

    /// The text of its value, when its value is text.
    fn text(&self) -> Option<String> {
        let value = self.0.children.first()?;
        (value.kind == "text").then(|| {
            value
                .props
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        })
    }
}

/// A route of steps, the ones reached marked, and an icon on its way to the next:
/// `Steps::new().step("Paid", "Feb 2").step("Shipped", "").reached(1).moving(Icon::Ship)`.
#[derive(Clone, Debug)]
#[must_use]
pub struct Steps(pub(super) Block);

impl Default for Steps {
    fn default() -> Self {
        Self::new()
    }
}

impl Steps {
    /// A route with no steps yet, none reached.
    pub fn new() -> Self {
        let mut block = Block::new("steps");
        block.set("steps", Value::Array(Vec::new()));
        block.set("reached", 0);
        block.set("color", Color::Primary.as_str());
        Self(block)
    }

    /// A step: its name, and a line under it, such as a date; `""` for none.
    pub fn step(mut self, label: impl Into<String>, note: impl Into<String>) -> Self {
        let step = serde_json::json!({ "label": label.into(), "note": note.into() });
        if let Some(Value::Array(steps)) = self.0.props.get_mut("steps") {
            steps.push(step);
        }
        self
    }

    /// A step with options of its own: `Step::new("Cancelled").color(Color::Danger)`.
    #[allow(clippy::should_implement_trait, reason = "adds a step, as the builder reads")]
    pub fn add(mut self, step: Step) -> Self {
        if let Some(Value::Array(steps)) = self.0.props.get_mut("steps") {
            steps.push(Value::Object(step.0));
        }
        self
    }

    /// How many steps, from the first, are reached.
    pub fn reached(mut self, count: usize) -> Self {
        self.0.set("reached", count);
        self
    }

    /// An icon on its way from the last step reached to the next, such as `Icon::Ship`.
    pub fn moving(mut self, icon: Icon) -> Self {
        self.0.set("moving", icon.name());
        self
    }

    /// The colour of the way travelled.
    pub fn color(mut self, color: Color) -> Self {
        self.0.set("color", color.as_str());
        self
    }

    /// One step under another, on every screen; a phone shows them so anyway.
    pub fn vertical(mut self) -> Self {
        self.0.set("vertical", true);
        self
    }
}

/// One step of [`Steps`], with options of its own.
#[derive(Clone, Debug)]
#[must_use]
pub struct Step(Map<String, Value>);

impl Step {
    conditional!();

    /// A step of this name.
    pub fn new(label: impl Into<String>) -> Self {
        let mut step = Map::new();
        step.insert("label".into(), Value::from(label.into()));
        step.insert("note".into(), Value::from(""));
        Self(step)
    }

    /// A line under its name, such as a date.
    pub fn note(mut self, text: impl Into<String>) -> Self {
        self.0.insert("note".into(), Value::from(text.into()));
        self
    }

    /// An icon in its dot, in place of the check mark or nothing.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.0.insert("icon".into(), Value::from(icon.name()));
        self
    }

    /// Its own colour, such as `Danger` for a step that went wrong.
    pub fn color(mut self, color: Color) -> Self {
        self.0.insert("color".into(), Value::from(color.as_str()));
        self
    }

    /// Where a click on its name leads.
    pub fn link(mut self, url: impl Into<String>) -> Self {
        self.0.insert("link".into(), Value::from(url.into()));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::sparkline;

    #[test]
    fn a_sparkline_fills_its_box() {
        let (line, area) = sparkline(&[1.0, 3.0, 2.0]).expect("a line");
        assert_eq!(line, "M0.0,22.0 L50.0,2.0 L100.0,12.0");
        assert!(area.ends_with("L100,24 L0,24 Z"));
        assert_eq!(sparkline(&[5.0]), None);
        assert!(sparkline(&[2.0, 2.0]).is_some());
    }
}

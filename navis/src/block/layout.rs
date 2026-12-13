//! Blocks that lay a page out and hold text: Section, Grid, Row, Card, Heading and Text.

use super::*;

/// A part of a page with a heading: `Section::new("Shipping").add(..)`.
#[derive(Clone, Debug)]
#[must_use]
pub struct Section(pub(super) Block);

impl Section {
    /// A section under this heading.
    pub fn new(heading: impl Into<String>) -> Self {
        let mut block = Block::new("section");
        block.set("heading", heading.into());
        Self(block)
    }

    /// A line under the heading.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.0.set("description", text.into());
        self
    }

    /// An icon before the heading.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.0.set("icon", icon.name());
        self
    }

    /// A click on its heading folds it.
    pub fn collapsible(mut self) -> Self {
        self.0.set("collapsible", true);
        self
    }

    /// It starts folded; makes it collapsible.
    pub fn collapsed(mut self) -> Self {
        self.0.set("collapsed", true);
        self.collapsible()
    }

    /// Its heading beside its content rather than above it, on a wide screen.
    pub fn aside(mut self) -> Self {
        self.0.set("aside", true);
        self
    }

    /// Less room inside it.
    pub fn compact(mut self) -> Self {
        self.0.set("compact", true);
        self
    }

    /// A quieter background, for something besides the main content.
    pub fn secondary(mut self) -> Self {
        self.0.set("secondary", true);
        self
    }

    /// Blocks beside the heading, such as buttons.
    pub fn actions(mut self, blocks: impl IntoIterator<Item = impl Into<Block>>) -> Self {
        let actions: Vec<Block> = blocks.into_iter().map(Into::into).collect();
        self.0
            .props
            .insert("actions".to_owned(), serde_json::to_value(actions).unwrap_or_default());
        self
    }

    /// A block under its content, set apart.
    pub fn footer(mut self, block: impl Into<Block>) -> Self {
        self.0.props.insert(
            "footer".to_owned(),
            serde_json::to_value(block.into()).unwrap_or_default(),
        );
        self
    }

    /// A block inside it.
    #[allow(
        clippy::should_implement_trait,
        reason = "adds a child block, as the page builder reads"
    )]
    pub fn add(mut self, block: impl Into<Block>) -> Self {
        self.0.children.push(block.into());
        self
    }
}

/// Blocks in columns: `Grid::new(Columns::Three).add(..)`. On a phone they stack.
#[derive(Clone, Debug)]
#[must_use]
pub struct Grid(pub(super) Block);

impl Grid {
    /// A grid of this many columns.
    pub fn new(columns: Columns) -> Self {
        let mut block = Block::new("grid");
        block.css("--nv-grid-columns", Some(columns.count().to_string()));
        Self(block)
    }

    /// The room between its blocks; medium by default.
    pub fn gap(mut self, space: impl Into<Space>) -> Self {
        self.0.css("gap", space.into().css());
        self
    }

    /// A block inside it.
    #[allow(
        clippy::should_implement_trait,
        reason = "adds a child block, as the page builder reads"
    )]
    pub fn add(mut self, block: impl Into<Block>) -> Self {
        self.0.children.push(block.into());
        self
    }
}

/// Blocks side by side: `Row::new().justify(Justify::Between).add(..)`.
#[derive(Clone, Debug)]
#[must_use]
pub struct Row(pub(super) Block);

impl Row {
    /// An empty row.
    pub fn new() -> Self {
        Self(Block::new("row"))
    }

    /// The room between its blocks; small by default.
    pub fn gap(mut self, space: impl Into<Space>) -> Self {
        self.0.css("gap", space.into().css());
        self
    }

    /// How its blocks are laid along it.
    pub fn justify(mut self, justify: Justify) -> Self {
        self.0.css("justify-content", Some(justify.css().to_owned()));
        self
    }

    /// Its blocks stay on one line when there isn't room, rather than going on to the next.
    pub fn without_wrap(mut self) -> Self {
        self.0.css("flex-wrap", Some("nowrap".to_owned()));
        self
    }

    /// Whether its blocks go on to the next line when there isn't room; on by default.
    #[deprecated(since = "0.5.0", note = "it wraps by default; use `.without_wrap()` to stop it")]
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.0
            .css("flex-wrap", Some(if wrap { "wrap" } else { "nowrap" }.to_owned()));
        self
    }

    /// A block inside it.
    #[allow(
        clippy::should_implement_trait,
        reason = "adds a child block, as the page builder reads"
    )]
    pub fn add(mut self, block: impl Into<Block>) -> Self {
        self.0.children.push(block.into());
        self
    }
}

impl Default for Row {
    fn default() -> Self {
        Self::new()
    }
}

/// A plain surface for blocks, without a heading.
#[derive(Clone, Debug)]
#[must_use]
pub struct Card(pub(super) Block);

impl Card {
    /// An empty card.
    pub fn new() -> Self {
        Self(Block::new("card"))
    }

    /// Where a click anywhere on it leads.
    pub fn link(mut self, url: impl Into<String>) -> Self {
        self.0.set("link", url.into());
        self
    }

    /// Less room inside it.
    pub fn compact(mut self) -> Self {
        self.0.set("compact", true);
        self
    }

    /// A block inside it.
    #[allow(
        clippy::should_implement_trait,
        reason = "adds a child block, as the page builder reads"
    )]
    pub fn add(mut self, block: impl Into<Block>) -> Self {
        self.0.children.push(block.into());
        self
    }
}

impl Default for Card {
    fn default() -> Self {
        Self::new()
    }
}

/// A heading inside a page's content.
#[derive(Clone, Debug)]
#[must_use]
pub struct Heading(pub(super) Block);

impl Heading {
    /// A heading of this text.
    pub fn new(text: impl Into<String>) -> Self {
        let mut block = Block::new("heading");
        block.set("text", text.into());
        block.set("size", Size::Medium.as_str());
        Self(block)
    }

    /// How big it is.
    pub fn size(mut self, size: Size) -> Self {
        self.0.set("size", size.as_str());
        self
    }
}

/// A line or a paragraph of text.
#[derive(Clone, Debug)]
#[must_use]
pub struct Text(pub(super) Block);

impl Text {
    /// This text or value: `Text::new("Two days")`, `Text::new(order.total)`.
    pub fn new(text: impl std::fmt::Display) -> Self {
        let mut block = Block::new("text");
        block.set("text", text.to_string());
        Self(block)
    }

    /// How big it is.
    pub fn size(mut self, size: Size) -> Self {
        self.0.set("size", size.as_str());
        self
    }

    /// How heavy it is.
    pub fn weight(mut self, weight: Weight) -> Self {
        self.0.css("font-weight", Some(weight.css().to_string()));
        self
    }

    /// Its colour.
    pub fn color(mut self, color: Color) -> Self {
        self.0.set("color", color.as_str());
        self
    }

    /// In the fixed-width font, as code and numbers to compare are.
    pub fn mono(mut self) -> Self {
        self.0.set("mono", true);
        self
    }

    /// An icon before it.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.0.set("icon", icon.name());
        self
    }

    /// A button beside it that copies it.
    pub fn copyable(mut self) -> Self {
        self.0.set("copy", true);
        self
    }

    /// A button beside it that copies it, when `copy` is true.
    #[deprecated(since = "0.4.0", note = "use `.copyable()`")]
    pub fn copy(self, copy: bool) -> Self {
        if copy { self.copyable() } else { self }
    }

    /// A tip shown where the pointer rests.
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.0.set("tooltip", text.into());
        self
    }
}

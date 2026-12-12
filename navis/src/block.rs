//! The blocks a page of the panel is built of, written in Rust: no HTML, no CSS.
//!
//! ```
//! use navis::block::{Grid, Heading, Section, Text};
//! use navis::{Columns, Space, Weight};
//!
//! let body = Grid::new(Columns::Two)
//!     .gap(Space::Large)
//!     .add(Section::new("Shipping").add(Text::new("Within two days.")))
//!     .add(Section::new("Returns").add(Text::new("Thirty days.").weight(Weight::Bold)));
//! # let _ = Heading::new("Help");
//! # let _ = body;
//! ```
//!
//! Every block takes the same settings: `padding`, `margin` and their sides, `width`,
//! `height`, `span`, `align`, `visible_from`, `hidden_on` and `class`.
//!
//! The captions of a block are translated by the panel's languages as it is drawn: headings,
//! labels, descriptions, tooltips, a button's question, a step's name and note. What it shows
//! as a value is not, as it may be data: a `Text`'s content, a badge, a stat's figure, a
//! detail's value. `cx.text(..)` translates those.

use serde::Serialize;
use serde_json::{Map, Value};

use crate::Icon;
use crate::form::Columns;
use crate::look::{Align, ButtonContent, Color, Height, Justify, Look, Screen, Side, Size, Space, Span, Weight, Width};
use crate::record_view::LabelPosition;

/// One block of a page, as any of its kinds turns into: [`Page::add`](crate::Page) takes
/// anything that does.
#[derive(Clone, Debug, Serialize)]
pub struct Block {
    kind: &'static str,
    props: Map<String, Value>,
    children: Vec<Block>,
    style: String,
    class: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    from: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hide_on: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    span: Option<String>,
    /// A page's form, whose fields are drawn when the page is.
    #[serde(skip)]
    form: Option<std::sync::Arc<crate::form::PageForm>>,
}

impl Block {
    fn new(kind: &'static str) -> Self {
        Self {
            kind,
            props: Map::new(),
            children: Vec::new(),
            style: String::new(),
            class: String::new(),
            from: None,
            hide_on: None,
            span: None,
            form: None,
        }
    }

    /// Draws the fields of every page form in `blocks` and points it at `action`, the page's
    /// address. A form with a handler is named by its place among the page's forms, `form-2`,
    /// which it sends as `_form`; one without sends to the page's `submit`. Each form shows only
    /// its own errors of those `flashed`, and what was typed only when it was the one sent back.
    /// Gives back each field's name and its label, which the messages under the fields name it
    /// by.
    pub(crate) fn draw_forms(
        blocks: &mut [Self],
        action: &str,
        names: &crate::i18n::Names<'_>,
        zone: &laravel::time::tz::TimeZone,
        columns: u8,
        flashed: &Flashed,
    ) -> Vec<(&'static str, String)> {
        let mut labels = Vec::new();
        let mut drawn = std::collections::HashMap::new();
        let drawing = Drawing {
            action,
            names,
            zone,
            columns,
            flashed,
        };
        Self::draw_forms_in(blocks, &drawing, &mut drawn, &mut labels);
        labels
    }

    fn draw_forms_in(
        blocks: &mut [Self],
        drawing: &Drawing<'_>,
        drawn: &mut std::collections::HashMap<String, usize>,
        labels: &mut Vec<(&'static str, String)>,
    ) {
        for block in blocks {
            if let Some(form) = block.form.clone() {
                form.check_columns(drawing.columns);
                let name = form.key.as_deref().map(|key| form_name(key, drawn));
                let mut sections = form.view(drawing.names, drawing.zone);
                if let Some(name) = &name {
                    // Two forms may have fields of the same name; their boxes keep apart.
                    for field in sections.iter_mut().flat_map(|section| &mut section.fields) {
                        field.id = format!("{}-{name}", field.id);
                    }
                }
                block.children = form_blocks(&sections, drawing.columns);
                block.set("action", drawing.action);
                block.set("submit", drawing.names.text(form.submit.as_deref().unwrap_or("Save")));
                let fields = sections.iter().flat_map(|section| &section.fields);
                let multipart = fields.clone().any(|field| matches!(field.control, "file" | "files"));
                block.set("multipart", multipart);
                let own: Vec<_> = fields.map(|field| (field.name, field.label.clone())).collect();
                block.set(
                    "errors",
                    drawing.flashed.errors_of(name.as_deref(), &own, drawing.names),
                );
                block.set("fresh", drawing.flashed.sent.as_deref() != name.as_deref());
                if let Some(name) = name {
                    block.set("name", name);
                }
                labels.extend(own);
            }
            Self::draw_forms_in(&mut block.children, drawing, drawn, labels);
        }
    }

    /// The handler of the page's form named `name`, as [`draw_forms`](Self::draw_forms) names
    /// them; none when no form of that name has one.
    pub(crate) fn form_run(blocks: &[Self], name: &str) -> Option<crate::page::Run> {
        let mut seen = std::collections::HashMap::new();
        Self::form_run_in(blocks, name, &mut seen)
    }

    fn form_run_in(
        blocks: &[Self],
        name: &str,
        seen: &mut std::collections::HashMap<String, usize>,
    ) -> Option<crate::page::Run> {
        for block in blocks {
            if let Some(form) = &block.form
                && let Some(key) = &form.key
                && form_name(key, seen) == name
            {
                return form.run.clone();
            }
            if let Some(run) = Self::form_run_in(&block.children, name, seen) {
                return Some(run);
            }
        }
        None
    }

    fn set(&mut self, name: &str, value: impl Into<Value>) {
        self.props.insert(name.to_owned(), value.into());
    }

    fn css(&mut self, property: &str, value: Option<String>) {
        if let Some(value) = value {
            self.style.push_str(&format!("{property}: {value}; "));
        }
    }
}

/// The name a page's form with a handler sends as `_form`: its handler's name, so a form shown
/// only sometimes doesn't move the others; a second form with the same handler is `name-2`.
fn form_name(key: &str, seen: &mut std::collections::HashMap<String, usize>) -> String {
    let count = seen.entry(key.to_owned()).or_insert(0);
    *count += 1;
    if *count == 1 {
        key.to_owned()
    } else {
        format!("{key}-{count}")
    }
}

/// A handler's name from its type's: `send_message` for `crate::pages::send_message`; a closure
/// takes the name of the function it is written in.
fn handler_key(type_name: &str) -> String {
    let segment = type_name
        .split("::")
        .filter(|segment| !segment.contains('{') && !segment.contains('<'))
        .last()
        .unwrap_or("form");
    let key: String = segment
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    if key.is_empty() { "form".to_owned() } else { key }
}

/// What the session flashed for a page's forms when one was sent back with what is wrong.
#[derive(Default)]
pub(crate) struct Flashed {
    /// The errors of every form: `{form: {field: [message]}}`.
    pub errors: Option<Value>,
    /// The `_form` of the form sent back; none for a form without a handler.
    pub sent: Option<String>,
}

impl Flashed {
    /// The errors of the form named `name`, or of a form without a handler, each field named by
    /// its label in `labels`, in the reader's language.
    fn errors_of(&self, name: Option<&str>, labels: &[(&str, String)], names: &crate::i18n::Names<'_>) -> Value {
        let bag = name.unwrap_or("default");
        let Some(errors) = self.errors.as_ref().and_then(|forms| forms.get(bag)) else {
            return Value::Object(Map::new());
        };
        let forms = Value::Object(Map::from_iter([(bag.to_owned(), errors.clone())]));
        crate::i18n::relabel_flashed(forms, labels, names.i18n, names.lang)
            .get(bag)
            .cloned()
            .unwrap_or_else(|| Value::Object(Map::new()))
    }
}

/// What every form of a page is drawn with.
struct Drawing<'a> {
    action: &'a str,
    names: &'a crate::i18n::Names<'a>,
    zone: &'a laravel::time::tz::TimeZone,
    columns: u8,
    flashed: &'a Flashed,
}

/// The settings every block takes, written once for each kind.
macro_rules! settings {
    ($($kind:ident),* $(,)?) => {$(
        impl $kind {
            /// The room inside it, on every side.
            pub fn padding(mut self, space: impl Into<Space>) -> Self {
                self.0.css("padding", space.into().css());
                self
            }
            /// The room inside it, left and right.
            pub fn padding_x(mut self, space: impl Into<Space>) -> Self {
                self.0.css("padding-inline", space.into().css());
                self
            }
            /// The room inside it, above and below.
            pub fn padding_y(mut self, space: impl Into<Space>) -> Self {
                self.0.css("padding-block", space.into().css());
                self
            }
            /// The room inside it, above.
            pub fn padding_top(mut self, space: impl Into<Space>) -> Self {
                self.0.css("padding-block-start", space.into().css());
                self
            }
            /// The room inside it, below.
            pub fn padding_bottom(mut self, space: impl Into<Space>) -> Self {
                self.0.css("padding-block-end", space.into().css());
                self
            }
            /// The room inside it, at the start: left in left-to-right languages.
            pub fn padding_start(mut self, space: impl Into<Space>) -> Self {
                self.0.css("padding-inline-start", space.into().css());
                self
            }
            /// The room inside it, at the end.
            pub fn padding_end(mut self, space: impl Into<Space>) -> Self {
                self.0.css("padding-inline-end", space.into().css());
                self
            }
            /// The room around it, on every side.
            pub fn margin(mut self, space: impl Into<Space>) -> Self {
                self.0.css("margin", space.into().css());
                self
            }
            /// The room around it, left and right.
            pub fn margin_x(mut self, space: impl Into<Space>) -> Self {
                self.0.css("margin-inline", space.into().css());
                self
            }
            /// The room around it, above and below.
            pub fn margin_y(mut self, space: impl Into<Space>) -> Self {
                self.0.css("margin-block", space.into().css());
                self
            }
            /// The room around it, above.
            pub fn margin_top(mut self, space: impl Into<Space>) -> Self {
                self.0.css("margin-block-start", space.into().css());
                self
            }
            /// The room around it, below.
            pub fn margin_bottom(mut self, space: impl Into<Space>) -> Self {
                self.0.css("margin-block-end", space.into().css());
                self
            }
            /// The room around it, at the start.
            pub fn margin_start(mut self, space: impl Into<Space>) -> Self {
                self.0.css("margin-inline-start", space.into().css());
                self
            }
            /// The room around it, at the end.
            pub fn margin_end(mut self, space: impl Into<Space>) -> Self {
                self.0.css("margin-inline-end", space.into().css());
                self
            }
            /// How wide it is: `Narrow` is 20 rem, `Medium` 32, `Wide` 48, `Full` all the
            /// room; or a [`Length`](crate::Length). A share or `Auto` leaves it as it is.
            pub fn width(mut self, width: impl Into<Width>) -> Self {
                self.0.css("width", width.into().css(["20rem", "32rem", "48rem", "100%"]));
                self
            }
            /// How high it is: `Small` is 8 rem, `Medium` 16, `Large` 24; or a
            /// [`Length`](crate::Length).
            pub fn height(mut self, height: impl Into<Height>) -> Self {
                self.0.css("height", height.into().css(["8rem", "16rem", "24rem"]));
                self
            }
            /// How many columns of the grid it is in it takes.
            pub fn span(mut self, span: Span) -> Self {
                self.0.span = Some(match span {
                    Span::Full => "full".to_owned(),
                    Span::Columns(columns) => columns.max(1).to_string(),
                });
                self
            }
            /// Where its text sits.
            pub fn align(mut self, align: Align) -> Self {
                self.0.css("text-align", Some(align.as_str().to_owned()));
                self
            }
            /// Shown only on this screen and wider ones.
            pub fn visible_from(mut self, screen: Screen) -> Self {
                self.0.from = screen.as_str();
                self
            }
            /// Hidden on this screen only.
            pub fn hidden_on(mut self, screen: Screen) -> Self {
                self.0.hide_on = Some(screen_range(screen));
                self
            }
            /// A class of the application's own stylesheet, for what the settings don't cover.
            /// Letters, digits, dashes and underscores; several separated by spaces.
            pub fn class(mut self, class: &str) -> Self {
                let clean: String = class
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' '))
                    .collect();
                self.0.class.push_str(&clean);
                self.0.class.push(' ');
                self
            }
        }

        impl From<$kind> for Block {
            fn from(block: $kind) -> Self {
                block.0
            }
        }
    )*};
}

/// The name `navis.css` gives the screens `screen` covers alone.
#[allow(deprecated)]
const fn screen_range(screen: Screen) -> &'static str {
    match screen {
        Screen::Phone | Screen::Small => "phone",
        Screen::Tablet | Screen::Medium => "tablet",
        Screen::Laptop | Screen::Large => "laptop",
        Screen::Desktop | Screen::ExtraLarge => "desktop",
        _ => "wide",
    }
}

/// A part of a page with a heading: `Section::new("Shipping").add(..)`.
#[derive(Clone, Debug)]
#[must_use]
pub struct Section(Block);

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

    /// Whether a click on its heading folds it.
    pub fn collapsible(mut self, collapsible: bool) -> Self {
        self.0.set("collapsible", collapsible);
        self
    }

    /// Whether it starts folded; makes it collapsible.
    pub fn collapsed(mut self, collapsed: bool) -> Self {
        self.0.set("collapsed", collapsed);
        if collapsed {
            self.0.set("collapsible", true);
        }
        self
    }

    /// Its heading beside its content rather than above it, on a wide screen.
    pub fn aside(mut self, aside: bool) -> Self {
        self.0.set("aside", aside);
        self
    }

    /// Less room inside it.
    pub fn compact(mut self, compact: bool) -> Self {
        self.0.set("compact", compact);
        self
    }

    /// A quieter background, for something besides the main content.
    pub fn secondary(mut self, secondary: bool) -> Self {
        self.0.set("secondary", secondary);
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
pub struct Grid(Block);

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
pub struct Row(Block);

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

    /// Whether its blocks go on to the next line when there isn't room; on by default.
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
pub struct Card(Block);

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
    pub fn compact(mut self, compact: bool) -> Self {
        self.0.set("compact", compact);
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
pub struct Heading(Block);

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
pub struct Text(Block);

impl Text {
    /// This text.
    pub fn new(text: impl Into<String>) -> Self {
        let mut block = Block::new("text");
        block.set("text", text.into());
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
    pub fn mono(mut self, mono: bool) -> Self {
        self.0.set("mono", mono);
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

/// A button: `Button::link("Export", "/admin/orders/export")`.
#[derive(Clone, Debug)]
#[must_use]
pub struct Button(Block);

impl Button {
    /// A button with this label that does nothing by itself, for the page's own script.
    pub fn new(label: impl Into<String>) -> Self {
        let mut block = Block::new("button");
        block.set("label", label.into());
        block.set("look", Look::Solid.as_str());
        block.set("color", Color::Primary.as_str());
        Self(block)
    }

    /// A button with this label that leads to `url`.
    pub fn link(label: impl Into<String>, url: impl Into<String>) -> Self {
        let mut button = Self::new(label);
        button.0.set("href", url.into());
        button
    }

    /// How it is drawn.
    pub fn look(mut self, look: Look) -> Self {
        self.0.set("look", look.as_str());
        self
    }

    /// Its colour.
    pub fn color(mut self, color: Color) -> Self {
        self.0.set("color", color.as_str());
        self
    }

    /// How big it is.
    pub fn size(mut self, size: Size) -> Self {
        self.0.set("size", size.as_str());
        self
    }

    /// An icon on it.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.0.set("icon", icon.name());
        self
    }

    /// Which side of the label its icon is on; before it by default.
    pub fn icon_side(mut self, side: Side) -> Self {
        self.0.set("icon_after", side == Side::End);
        self
    }

    /// What it shows: its icon, its label or both; both by default.
    pub fn content(mut self, content: ButtonContent) -> Self {
        self.0.set(
            "content",
            match content {
                ButtonContent::Icon => "icon",
                ButtonContent::Label => "label",
                _ => "both",
            },
        );
        self
    }

    /// Whether its link opens in a new tab.
    pub fn new_tab(mut self, new_tab: bool) -> Self {
        self.0.set("new_tab", new_tab);
        self
    }

    /// A question asked before it goes on.
    pub fn confirm(mut self, question: impl Into<String>) -> Self {
        self.0.set("confirm", question.into());
        self
    }

    /// Whether it is shown but can't be pressed.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.0.set("disabled", disabled);
        self
    }

    /// A tip shown where the pointer rests.
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.0.set("tooltip", text.into());
        self
    }

    /// A small count on its corner, such as `3`.
    pub fn badge(mut self, text: impl Into<String>) -> Self {
        self.0.set("badge", text.into());
        self
    }
}

/// A short label in a colour: a status, a tag.
#[derive(Clone, Debug)]
#[must_use]
pub struct Badge(Block);

impl Badge {
    /// A badge of this text, neutral.
    pub fn new(text: impl Into<String>) -> Self {
        let mut block = Block::new("badge");
        block.set("text", text.into());
        block.set("color", Color::Neutral.as_str());
        block.set("size", Size::Medium.as_str());
        Self(block)
    }

    /// Its colour.
    pub fn color(mut self, color: Color) -> Self {
        self.0.set("color", color.as_str());
        self
    }

    /// How big it is.
    pub fn size(mut self, size: Size) -> Self {
        self.0.set("size", size.as_str());
        self
    }

    /// An icon before its text.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.0.set("icon", icon.name());
        self
    }

    /// A dot of its colour before its text.
    pub fn dot(mut self, dot: bool) -> Self {
        self.0.set("dot", dot);
        self
    }

    /// Where a click on it leads.
    pub fn link(mut self, url: impl Into<String>) -> Self {
        self.0.set("link", url.into());
        self
    }

    /// A tip shown where the pointer rests.
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        self.0.set("tooltip", text.into());
        self
    }

    /// What the menu draws of it: its text, colour, tooltip, icon and dot.
    pub(crate) fn menu(&self) -> Value {
        let mut props = self.0.props.clone();
        for name in ["tooltip", "icon", "dot"] {
            props.entry(name).or_insert(Value::Null);
        }
        Value::Object(props)
    }
}

/// A message set apart from the page: a note, a warning, an error.
#[derive(Clone, Debug)]
#[must_use]
pub struct Callout(Block);

impl Callout {
    /// A callout under this heading, neutral.
    pub fn new(heading: impl Into<String>) -> Self {
        let mut block = Block::new("callout");
        block.set("heading", heading.into());
        block.set("color", Color::Neutral.as_str());
        Self(block)
    }

    /// Text under the heading.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.0.set("description", text.into());
        self
    }

    /// Its colour: its icon follows, unless it has one of its own.
    pub fn color(mut self, color: Color) -> Self {
        self.0.set("color", color.as_str());
        self
    }

    /// Its icon.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.0.set("icon", icon.name());
        self
    }

    /// Blocks under its text, such as buttons.
    pub fn actions(mut self, blocks: impl IntoIterator<Item = impl Into<Block>>) -> Self {
        let actions: Vec<Block> = blocks.into_iter().map(Into::into).collect();
        self.0
            .props
            .insert("actions".to_owned(), serde_json::to_value(actions).unwrap_or_default());
        self
    }

    /// Whether a button closes it for this page view; without the script too.
    pub fn dismissible(mut self, dismissible: bool) -> Self {
        self.0.set("dismissible", dismissible);
        self
    }
}

/// Nothing here yet: an icon, a heading, what to do next.
#[derive(Clone, Debug)]
#[must_use]
pub struct EmptyState(Block);

impl EmptyState {
    /// An empty state under this heading.
    pub fn new(heading: impl Into<String>) -> Self {
        let mut block = Block::new("empty");
        block.set("heading", heading.into());
        Self(block)
    }

    /// Text under the heading.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.0.set("description", text.into());
        self
    }

    /// Its icon; an inbox by default.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.0.set("icon", icon.name());
        self
    }

    /// Less room around it.
    pub fn compact(mut self, compact: bool) -> Self {
        self.0.set("compact", compact);
        self
    }

    /// Blocks under its text, such as a button that creates the first record.
    pub fn actions(mut self, blocks: impl IntoIterator<Item = impl Into<Block>>) -> Self {
        let actions: Vec<Block> = blocks.into_iter().map(Into::into).collect();
        self.0
            .props
            .insert("actions".to_owned(), serde_json::to_value(actions).unwrap_or_default());
        self
    }
}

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
pub struct Stat(Block);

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
pub struct Detail(Block);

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

/// A form of the page's own, of the fields of the input struct `T`, and the handler that takes
/// what it sends, checked by `T`'s rules first, with what is wrong shown under its fields:
///
/// ```ignore
/// InputForm::new().run(send_message).field(CustomerMessage::body).textarea()
/// ```
///
/// `T` is the handler's last argument, so the form doesn't name it. `.fill(&settings)` starts
/// from the values of anything with fields of the same names, such as a model.
#[must_use]
pub struct InputForm<T> {
    form: crate::form::PageForm,
    settings: Block,
    input: std::marker::PhantomData<fn() -> T>,
}

impl<T: serde::de::DeserializeOwned> InputForm<T> {
    /// The form of `T`'s fields, empty; `.run(handler)` gives it its handler and `T`.
    ///
    /// `InputForm::<T>::new()` without `.run(..)` sends to the page's `submit`, which is
    /// deprecated: give the form its handler with `.run(..)`.
    pub fn new() -> Self {
        Self {
            form: crate::form::PageForm::of::<T>(),
            settings: Block::new("input-form"),
            input: std::marker::PhantomData,
        }
    }

    /// The handler that takes what the form sends: an `async fn` whose arguments are
    /// extractors, such as `RecordContext<User, Customer>` or `Inject<Mailer>`, and last the
    /// input struct `T`, returning `navis::Result<Done>`. The form's fields are `T`'s.
    ///
    /// A page may have several forms, each with its handler: a form sends its place among the
    /// page's forms, and only its own fields show what is wrong with what it sent.
    pub fn run<F, Args>(mut self, handler: F) -> Self
    where
        F: crate::page::SubmitHandler<Args, Input = T> + Clone + Sync,
    {
        self.form.run = Some(std::sync::Arc::new(move |parts, request| {
            handler.clone().call(parts, request)
        }));
        self.form.key = Some(handler_key(std::any::type_name::<F>()));
        self
    }

    /// The values it starts from, by field name: a model, an input struct or a map.
    ///
    /// # Panics
    ///
    /// When `values` doesn't serialize to a map of fields.
    pub fn fill(mut self, values: impl serde::Serialize) -> Self {
        match serde_json::to_value(values) {
            Ok(Value::Object(values)) => self.form.values = values,
            _ => panic!("Navis: a form is filled from something with fields, such as a struct"),
        }
        self
    }

    /// How many columns its fields are laid out in; the panel's otherwise.
    pub fn columns(mut self, columns: crate::Columns) -> Self {
        self.form.columns = Some(columns);
        self
    }

    /// The text of its button, `Save` by default.
    pub fn submit_label(mut self, text: impl Into<String>) -> Self {
        self.form.submit = Some(text.into());
        self
    }
}

impl<T: serde::de::DeserializeOwned> InputForm<T> {
    /// Names the field the options after it describe: `.field(Message::body).textarea()`.
    /// `#[derive(navis::Fields)]` on the input struct gives its fields these names.
    pub fn field<V>(mut self, field: InputField<T, V>) -> Self {
        self.form.select(field.name, std::any::type_name::<T>());
        self
    }

    /// The field's label, in place of its name in words.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.form.label(text.into());
        self
    }

    /// A line of help under the field.
    pub fn helper(mut self, text: impl Into<String>) -> Self {
        self.form.helper(text.into());
        self
    }

    /// What the empty field shows.
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.form.placeholder(text.into());
        self
    }

    /// Edits the text in a box of several lines.
    pub fn textarea(mut self) -> Self {
        self.form.textarea();
        self
    }

    /// The field takes the form's whole width.
    pub fn wide(mut self) -> Self {
        self.form.wide();
        self
    }

    /// The field takes this many of its section's columns.
    ///
    /// # Panics
    ///
    /// When the page is drawn, if the field spans more columns than the form has.
    pub fn span(mut self, columns: crate::Columns) -> Self {
        self.form.span(columns);
        self
    }

    /// Starts a section at the field named next, under this heading.
    ///
    /// # Panics
    ///
    /// When the form is put on the page, if no field is named after it.
    pub fn section(mut self, heading: impl Into<String>) -> Self {
        self.form.section(heading.into());
        self
    }

    /// A line under the heading of the section just started.
    pub fn section_description(mut self, text: impl Into<String>) -> Self {
        self.form.section_description(text.into());
        self
    }
}

/// A field of an input struct `T`, holding a `V`, by its name: what `#[derive(navis::Fields)]`
/// gives the struct, as `Message::body`, for [`InputForm::field`].
pub struct InputField<T, V> {
    name: &'static str,
    of: std::marker::PhantomData<fn() -> (T, V)>,
}

impl<T, V> InputField<T, V> {
    /// The field named `name`; what `#[derive(navis::Fields)]` writes.
    #[doc(hidden)]
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            of: std::marker::PhantomData,
        }
    }
}

impl<T, V> Clone for InputField<T, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, V> Copy for InputField<T, V> {}

impl<T: serde::de::DeserializeOwned> Default for InputForm<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> From<InputForm<T>> for Block {
    fn from(form: InputForm<T>) -> Self {
        form.form.check_sections();
        let mut block = form.settings;
        block.form = Some(std::sync::Arc::new(form.form));
        block
    }
}

/// A route of steps, the ones reached marked, and an icon on its way to the next:
/// `Steps::new().step("Paid", "Feb 2").step("Shipped", "").reached(1).moving(Icon::Ship)`.
#[derive(Clone, Debug)]
#[must_use]
pub struct Steps(Block);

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
    pub fn vertical(mut self, vertical: bool) -> Self {
        self.0.set("vertical", vertical);
        self
    }
}

/// One step of [`Steps`], with options of its own.
#[derive(Clone, Debug)]
#[must_use]
pub struct Step(Map<String, Value>);

impl Step {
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

impl From<&str> for Block {
    fn from(text: &str) -> Self {
        Text::new(text).into()
    }
}

impl From<String> for Block {
    fn from(text: String) -> Self {
        Text::new(text).into()
    }
}

/// A record's page, as blocks: its sections, each a grid of its values drawn as the table and
/// the form draw them.
pub(crate) fn record_blocks(sections: &[crate::record_view::EntrySection], columns: u8) -> Vec<Block> {
    sections
        .iter()
        .map(|section| {
            let mut grid = Block::new("entries");
            grid.set("columns", section.columns.unwrap_or(columns));
            for entry in &section.entries {
                let mut block = Block::new("entry");
                block.set("label", entry.label.clone());
                block.set("label_position", entry.label_position);
                block.set("kind", entry.kind);
                let notes = [
                    ("hint", &entry.hint),
                    ("helper", &entry.helper),
                    ("prefix", &entry.prefix),
                    ("suffix", &entry.suffix),
                ];
                for (name, text) in notes {
                    if let Some(text) = text {
                        block.set(name, text.clone());
                    }
                }
                if let Some(color) = entry.color {
                    block.set("color", color);
                }
                block.span = Some(entry.span.to_owned());
                let mut value = Block::new("value");
                value
                    .props
                    .insert("entry".to_owned(), serde_json::to_value(entry).unwrap_or_default());
                block.children.push(value);
                grid.children.push(block);
            }
            if section.heading.is_none() && section.description.is_none() {
                return grid;
            }
            let mut wrapper = Block::new("section");
            if let Some(heading) = &section.heading {
                wrapper.set("heading", heading.clone());
            }
            if let Some(description) = &section.description {
                wrapper.set("description", description.clone());
            }
            wrapper.set("collapsible", section.collapsible);
            wrapper.set("collapsed", section.collapsed);
            wrapper.set("aside", section.aside);
            wrapper.children.push(grid);
            wrapper
        })
        .collect()
}

/// A form's sections as blocks: each a grid of its fields, with the blocks the form put among
/// them; a block takes the grid's whole width unless it says otherwise.
pub(crate) fn form_blocks(sections: &[crate::form::SectionView], columns: u8) -> Vec<Block> {
    sections
        .iter()
        .map(|section| {
            let mut grid = Block::new("form-grid");
            grid.set("columns", section.columns.unwrap_or(columns));
            let mut placed = section.blocks.iter().peekable();
            for (at, field) in section.fields.iter().enumerate() {
                while let Some((_, block)) = placed.next_if(|(before, _)| *before == at) {
                    grid.children.push(among_fields(block));
                }
                let mut block = Block::new("field");
                block
                    .props
                    .insert("field".to_owned(), serde_json::to_value(field).unwrap_or_default());
                grid.children.push(block);
            }
            for (_, block) in placed {
                grid.children.push(among_fields(block));
            }
            if section.heading.is_none() && section.description.is_none() {
                return grid;
            }
            let mut wrapper = Block::new("section");
            if let Some(heading) = &section.heading {
                wrapper.set("heading", heading.clone());
            }
            if let Some(description) = &section.description {
                wrapper.set("description", description.clone());
            }
            wrapper.children.push(grid);
            wrapper
        })
        .collect()
}

/// The texts of each kind of block a developer writes as captions, which the panel translates
/// as it translates a column's label: headings, labels, descriptions, notes. Values and free
/// text (a `Text`'s content, a badge, a stat's figure, a detail's value) are left as they are:
/// they may be data.
const CAPTIONS: &[(&str, &[&str])] = &[
    ("section", &["heading", "description"]),
    ("callout", &["heading", "description"]),
    ("empty", &["heading", "description"]),
    ("heading", &["text"]),
    ("button", &["label", "tooltip", "confirm"]),
    ("text", &["tooltip"]),
    ("badge", &["tooltip"]),
    ("stat", &["label", "description"]),
    ("entry", &["label", "hint", "helper", "placeholder"]),
];

/// Translates the captions of `blocks`, serialized, and of the blocks inside them, into the
/// reader's language. A text with no translation stays as it is, so a caption the developer
/// translated already, or a name from the database, comes through unchanged.
pub(crate) fn translate_captions(blocks: &mut Value, names: &crate::i18n::Names<'_>) {
    match blocks {
        Value::Array(blocks) => {
            for block in blocks {
                translate_captions(block, names);
            }
        }
        Value::Object(block) => {
            let kind = block.get("kind").and_then(Value::as_str).unwrap_or_default().to_owned();
            if let Some(Value::Object(props)) = block.get_mut("props") {
                translate_props(&kind, props, names);
            }
            if let Some(children) = block.get_mut("children") {
                translate_captions(children, names);
            }
        }
        _ => {}
    }
}

/// Translates the captions among the `props` of a block of `kind`, and the blocks it holds
/// among them: a section's actions and footer, a callout's actions.
fn translate_props(kind: &str, props: &mut Map<String, Value>, names: &crate::i18n::Names<'_>) {
    let captions = CAPTIONS
        .iter()
        .find(|(of, _)| *of == kind)
        .map_or(&[][..], |(_, captions)| *captions);
    for caption in captions {
        translate_text(props.get_mut(*caption), names);
    }
    if kind == "steps"
        && let Some(Value::Array(steps)) = props.get_mut("steps")
    {
        for step in steps {
            translate_text(step.get_mut("label"), names);
            translate_text(step.get_mut("note"), names);
        }
    }
    for held in ["actions", "footer"] {
        if let Some(blocks) = props.get_mut(held) {
            translate_captions(blocks, names);
        }
    }
}

/// `text` in the reader's language, when it is text and not empty.
fn translate_text(text: Option<&mut Value>, names: &crate::i18n::Names<'_>) {
    if let Some(Value::String(text)) = text
        && !text.is_empty()
    {
        *text = names.text(text);
    }
}

/// A block among a form's fields: the whole row, unless it takes columns of its own.
fn among_fields(block: &Block) -> Block {
    let mut block = block.clone();
    if block.span.is_none() {
        block.span = Some("full".to_owned());
    }
    block.class.push_str("nv-form-item ");
    block
}

settings!(
    Section, Grid, Row, Card, Heading, Text, Button, Badge, Callout, EmptyState, Stat, Detail, Steps
);

#[cfg(test)]
mod tests {
    #[test]
    fn a_page_form_is_known_by_its_handler() {
        assert_eq!(super::handler_key("demo::packing::send_message"), "send_message");
        assert_eq!(super::handler_key("demo::pages::people::{{closure}}"), "people");
        let mut seen = std::collections::HashMap::new();
        assert_eq!(super::form_name("invite", &mut seen), "invite");
        assert_eq!(super::form_name("invite", &mut seen), "invite-2");
    }

    use super::*;
    use crate::look::Length;

    #[test]
    fn settings_become_css() {
        let block: Block = Card::new()
            .padding(Space::Large)
            .margin_top(Length::px(20))
            .width(Width::Medium)
            .span(Span::Columns(2))
            .visible_from(Screen::Tablet)
            .hidden_on(Screen::Wide)
            .class("promo \"><script>")
            .into();
        assert_eq!(
            block.style,
            "padding: var(--nv-space-7); margin-block-start: 20px; width: 32rem; "
        );
        assert_eq!(block.span.as_deref(), Some("2"));
        assert_eq!((block.from, block.hide_on), (Some("md"), Some("wide")));
        assert_eq!(block.class, "promo script ");
    }

    #[test]
    fn a_sparkline_fills_its_box() {
        let (line, area) = sparkline(&[1.0, 3.0, 2.0]).expect("a line");
        assert_eq!(line, "M0.0,22.0 L50.0,2.0 L100.0,12.0");
        assert!(area.ends_with("L100,24 L0,24 Z"));
        assert_eq!(sparkline(&[5.0]), None);
        assert!(sparkline(&[2.0, 2.0]).is_some());
    }

    #[test]
    fn blocks_nest() {
        let block: Block = Grid::new(Columns::Two)
            .add(Section::new("Shipping").description("Fast").add(Text::new("Two days")))
            .into();
        let json = serde_json::to_value(&block).expect("a block serializes");
        assert_eq!(json["kind"], "grid");
        assert_eq!(json["children"][0]["props"]["heading"], "Shipping");
        assert_eq!(json["children"][0]["children"][0]["props"]["text"], "Two days");
    }
}

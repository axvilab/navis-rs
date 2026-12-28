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

use std::collections::HashMap;
use std::marker::PhantomData;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::Icon;
use crate::form::Columns;
use crate::look::{Align, ButtonContent, Color, Height, Justify, Look, Screen, Side, Size, Space, Span, Weight, Width};
use crate::record_view::LabelPosition;

pub mod chart;
mod code;
mod content;
mod data_table;
mod figures;
pub(crate) mod html_preview;
mod input;
mod layout;
mod live;
pub(crate) mod progress;
mod records;
pub(crate) mod template;
pub(crate) mod waterfall;

pub use self::chart::Chart;
pub use self::code::{Code, CodeLanguage, JsonView};
pub(crate) use self::code::{Token, tokens};
pub use self::content::*;
pub use self::data_table::DataTable;
pub use self::figures::*;
pub use self::html_preview::HtmlPreview;
pub use self::input::*;
pub use self::layout::*;
pub use self::live::*;
pub use self::progress::Progress;
pub use self::records::{ListColumns, RecordList};
pub(crate) use self::records::{ListIds, Picked, Records};
pub use self::template::Template;
pub use self::waterfall::{Bar, Waterfall};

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
    /// A live block's handler, until the block is worked out.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "live::misplaced")]
    live: Option<live::LiveRun>,
    /// What a list of records asks of its resource, until it is worked out.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "records::misplaced")]
    records: Option<records::Records>,
    /// What a table of rows asks of its data, until it is worked out.
    #[serde(skip_serializing_if = "Option::is_none", serialize_with = "data_table::misplaced")]
    data: Option<data_table::DataAsk>,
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
            live: None,
            records: None,
            data: None,
        }
    }

    /// Draws the fields of every page form in `blocks` and points it at `action`, the page's
    /// address. A form with a handler sends its name, [`form_name`]'s, as `_form`. Each form shows
    /// only its own errors of those `flashed`, and what was typed only when it was the one sent
    /// back.
    /// Gives back each field's name and its label, which the messages under the fields name it
    /// by.
    pub(crate) fn draw_forms(
        blocks: &mut [Self],
        action: &str,
        names: &crate::i18n::Names<'_>,
        zone: &laravel::time::tz::TimeZone,
        columns: u8,
        flashed: &Flashed,
    ) -> Vec<(&'static str, crate::i18n::Label)> {
        let mut labels = Vec::new();
        let mut drawn = HashMap::new();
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
        drawn: &mut HashMap<String, usize>,
        labels: &mut Vec<(&'static str, crate::i18n::Label)>,
    ) {
        for block in blocks {
            if let Some(form) = block.form.clone() {
                form.check_columns(drawing.columns);
                form.check_controls();
                let name = form.key.as_deref().map(|key| form_name(key, drawn));
                let mut sections = form.view(drawing.names, drawing.zone);
                // Filters have nothing wrong and nothing typed to bring back: the page reads the
                // address, and the form shows what it read.
                let filters = form.filters.is_some();
                // A page with what is wrong in one of its forms leads to that, not to a field of
                // another form.
                if drawing.flashed.errors.is_some() {
                    crate::form::without_autofocus(&mut sections);
                }
                if let Some(name) = &name {
                    // Two forms may have fields of the same name; their boxes keep apart.
                    for field in sections.iter_mut().flat_map(|section| &mut section.fields) {
                        field.id = format!("{}-{name}", field.id);
                    }
                }
                // Without columns of its own a form of filters is a row, each as wide as it needs.
                let columns = if filters { 0 } else { drawing.columns };
                block.children = form_blocks(&sections, columns, true);
                // A form of the panel's own may post to another address than its page's.
                if !block.props.contains_key("action") {
                    block.set("action", drawing.action);
                }
                block.set(
                    "submit",
                    drawing
                        .names
                        .text(form.submit.as_deref().unwrap_or(if filters { "Apply" } else { "Save" })),
                );
                let fields = sections.iter().flat_map(|section| &section.fields);
                let multipart = fields.clone().any(|field| matches!(field.control, "file" | "files"));
                block.set("multipart", multipart);
                if let Some(on) = form.precognitive {
                    block.set("precognitive", on);
                }
                let own: Vec<_> = fields.map(|field| (field.name, field.message_label())).collect();
                let errors = if filters {
                    Value::Object(Map::new())
                } else {
                    drawing.flashed.errors_of(name.as_deref(), &own, drawing.names)
                };
                block.set("errors", errors);
                block.set("fresh", filters || drawing.flashed.sent.as_deref() != name.as_deref());
                if let Some(name) = name {
                    block.set("name", name);
                }
                if !filters {
                    labels.extend(own);
                }
            }
            Self::draw_forms_in(&mut block.children, drawing, drawn, labels);
        }
    }

    /// Points the forms of filters among `blocks` at `path`, their page's address, keeping the rest
    /// of its `query`, what isn't theirs. Says whether there are any.
    pub(crate) fn place_filters(blocks: &mut [Self], path: &str, query: &[(String, String)]) -> bool {
        let mut any = false;
        for block in blocks {
            if let Some((form, filters)) = block.form.as_ref().and_then(|form| Some((form, form.filters?))) {
                any = true;
                // A list is sent as `status[]`.
                let own = |name: &str| form.has_field(name.split('[').next().unwrap_or(name));
                let kept: Vec<_> = query.iter().filter(|(name, _)| !own(name)).cloned().collect();
                let rest = form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(&kept)
                    .finish();
                block.set("action", path);
                block.set("chosen", filters.chosen);
                block.set(
                    "defaults",
                    if rest.is_empty() {
                        path.to_owned()
                    } else {
                        format!("{path}?{rest}")
                    },
                );
                block.set("kept", serde_json::json!(kept));
            }
            any |= Self::place_filters(&mut block.children, path, query);
        }
        any
    }

    /// The blocks of shortcuts among `blocks` and the blocks inside them.
    pub(crate) fn shortcuts_in<'a>(blocks: &'a mut [Self], found: &mut Vec<&'a mut Self>) {
        for block in blocks {
            if block.kind == "shortcuts" {
                found.push(block);
            } else {
                Self::shortcuts_in(&mut block.children, found);
            }
        }
    }

    /// The page's form named `name`, as [`draw_forms`](Self::draw_forms) names them, for its
    /// handler and its fields' kinds; none when no form of that name has a handler.
    pub(crate) fn form_run(blocks: &[Self], name: &str) -> Option<std::sync::Arc<crate::form::PageForm>> {
        let mut seen = HashMap::new();
        Self::form_run_in(blocks, name, &mut seen)
    }

    fn form_run_in(
        blocks: &[Self],
        name: &str,
        seen: &mut HashMap<String, usize>,
    ) -> Option<std::sync::Arc<crate::form::PageForm>> {
        for block in blocks {
            if let Some(form) = &block.form
                && let Some(key) = &form.key
                && form_name(key, seen) == name
            {
                return form.run.is_some().then(|| std::sync::Arc::clone(form));
            }
            if let Some(run) = Self::form_run_in(&block.children, name, seen) {
                return Some(run);
            }
        }
        None
    }

    pub(crate) fn set(&mut self, name: &str, value: impl Into<Value>) {
        self.props.insert(name.to_owned(), value.into());
    }

    /// Keeps `held`, such as other blocks, as the template has it, under `name`.
    fn hold(&mut self, name: &str, held: &(impl Serialize + ?Sized)) {
        self.set(name, serde_json::to_value(held).unwrap_or_default());
    }

    /// A QR code the framework drew, dark on white in every theme, so any camera reads it, and
    /// beside it what to do with it.
    pub(crate) fn qr_code(svg: String, beside: impl IntoIterator<Item = Self>) -> Self {
        let mut block = Self::new("qr-code");
        block.set("svg", svg);
        block.children.extend(beside);
        block
    }

    /// Recovery codes, with buttons that copy them and save them as a file.
    pub(crate) fn recovery_codes(codes: &[String]) -> Self {
        let mut block = Self::new("recovery-codes");
        block.set("codes", codes);
        let file = codes.iter().map(|code| format!("{code}%0A")).collect::<String>();
        block.set("file", format!("data:text/plain;charset=utf-8,{file}"));
        block
    }

    /// Adds `value` to the list under `name`.
    fn push(&mut self, name: &str, value: Value) {
        match self.props.get_mut(name) {
            Some(Value::Array(all)) => all.push(value),
            _ => self.set(name, vec![value]),
        }
    }

    /// Where a click leads, under `name`, when a link may lead there.
    fn set_link(&mut self, name: &str, url: String) {
        if let Some(url) = crate::url::link_address(url) {
            self.set(name, url);
        }
    }

    fn css(&mut self, property: &str, value: Option<String>) {
        if let Some(value) = value {
            self.style.push_str(&format!("{property}: {value}; "));
        }
    }
}

/// The name a page's form with a handler sends as `_form`: its handler's name, so a form shown
/// only sometimes doesn't move the others; a second form with the same handler is `name-2`.
fn form_name(key: &str, seen: &mut HashMap<String, usize>) -> String {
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
    fn errors_of(
        &self,
        name: Option<&str>,
        labels: &[(&str, crate::i18n::Label)],
        names: &crate::i18n::Names<'_>,
    ) -> Value {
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
    ($($kind:ident $(<$($of:ident),*>)?),* $(,)?) => {$(
        impl $(<$($of),*>)? $kind $(<$($of),*>)? {
            conditional!();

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
            pub fn span(mut self, span: impl Into<Span>) -> Self {
                self.0.span = Some(match span.into() {
                    Span::Full => "full".to_owned(),
                    Span::Columns(columns) => columns.count().to_string(),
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
            ///
            /// # Panics
            ///
            /// In a debug build, when the class holds another character, `"btn.primary"`; a
            /// release build leaves the character out and logs it once.
            #[track_caller]
            pub fn class(mut self, class: &str) -> Self {
                self.0.class.push_str(&class_checked(class));
                self.0.class.push(' ');
                self
            }
        }
    )*};
}

/// Each of these kinds is a block as it is; a chart is one only once it has a series.
macro_rules! into_block {
    ($($kind:ident),* $(,)?) => {$(
        impl From<$kind> for Block {
            fn from(block: $kind) -> Self {
                block.0
            }
        }
    )*};
}

/// `class` with only the characters a class may hold. A block is built for each request, so
/// the type can't refuse a text and a panic would fail a page in production: a debug build
/// stops at the page that shows it, a release build drops the rest and logs it once.
#[track_caller]
fn class_checked(class: &str) -> std::borrow::Cow<'_, str> {
    let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ' ');
    if class.chars().all(allowed) {
        return std::borrow::Cow::Borrowed(class);
    }
    let message = format!(
        "Navis: the class `{class}` holds a character a class can't; use letters, digits, `-` and `_`, several separated by spaces"
    );
    if cfg!(debug_assertions) {
        panic!("{message}");
    }
    static LOGGED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        tracing::warn!("{message} (at {})", std::panic::Location::caller());
    }
    std::borrow::Cow::Owned(class.chars().filter(|c| allowed(*c)).collect())
}

/// The name `navis.css` gives the screens `screen` covers alone.
const fn screen_range(screen: Screen) -> &'static str {
    match screen {
        Screen::Phone => "phone",
        Screen::Tablet => "tablet",
        Screen::Laptop => "laptop",
        Screen::Desktop => "desktop",
        _ => "wide",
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

/// Several blocks as one, under each other: what a [`Live`] block's handler gives for more than
/// one.
impl From<Vec<Block>> for Block {
    fn from(blocks: Vec<Block>) -> Self {
        let mut group = Block::new("group");
        group.children = blocks;
        group
    }
}

/// A record's page, as blocks: its sections, each a grid of its values drawn as the table and
/// the form draw them, in their tabs, with their fieldsets.
pub(crate) fn record_blocks(sections: &[crate::record_view::EntrySection], columns: u8) -> Vec<Block> {
    let runs = sections.iter().map(|section| {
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
            value.hold("entry", entry);
            block.children.push(value);
            grid.children.push(block);
        }
        Run {
            step: None,
            tab: section.tab.as_ref(),
            heading: section.heading.as_deref(),
            description: section.description.as_deref(),
            collapsible: section.collapsible,
            collapsed: section.collapsed,
            aside: section.aside,
            legend: section.legend.as_deref(),
            grid: (!section.entries.is_empty()).then_some(grid),
            fields: Vec::new(),
        }
    });
    laid_out(runs, false)
}

/// A form's sections as blocks: each a grid of its fields, with the blocks the form put among
/// them; a block takes the grid's whole width unless it says otherwise. Sections sit in their
/// tabs and steps, fieldsets in their sections. A `wizard` shows its steps one at a time, with
/// "Next" between them; otherwise, as on the form for a record, steps are tabs.
pub(crate) fn form_blocks(sections: &[crate::form::SectionView], columns: u8, wizard: bool) -> Vec<Block> {
    let runs = sections.iter().map(|section| Run {
        step: section.step.as_ref(),
        tab: section.tab.as_ref(),
        heading: section.heading.as_deref(),
        description: section.description.as_deref(),
        collapsible: section.collapsible,
        collapsed: section.collapsed,
        aside: section.aside,
        legend: section.legend.as_deref(),
        grid: (!section.fields.is_empty() || !section.blocks.is_empty()).then(|| form_grid(section, columns)),
        fields: section.fields.iter().map(|field| field.name).collect(),
    });
    laid_out(runs, wizard)
}

/// A run of a form's fields or a record's values in one grid, and what starts with it.
struct Run<'a> {
    step: Option<&'a crate::form::PartView>,
    tab: Option<&'a crate::form::PartView>,
    heading: Option<&'a str>,
    description: Option<&'a str>,
    collapsible: bool,
    collapsed: bool,
    aside: bool,
    legend: Option<&'a str>,
    /// Its grid, unless it has nothing to show.
    grid: Option<Block>,
    /// The names of its fields, which a tab, a step or a folded section counts errors of.
    fields: Vec<&'static str>,
}

/// `runs` as blocks: each in its section, fieldset, tab and step. A `wizard` shows its steps
/// one at a time; otherwise steps are tabs.
fn laid_out<'a>(runs: impl Iterator<Item = Run<'a>>, wizard: bool) -> Vec<Block> {
    let mut form = Part::default();
    let mut steps: Vec<(&crate::form::PartView, Part)> = Vec::new();
    for run in runs {
        if let Some(step) = run.step {
            steps.push((step, Part::default()));
        }
        let part = match steps.last_mut() {
            Some((_, part)) => part,
            None => &mut form,
        };
        part.add(run);
    }
    let mut blocks = form.blocks();
    let steps: Vec<_> = steps.into_iter().filter(|(_, part)| !part.is_empty()).collect();
    if steps.is_empty() {
        return blocks;
    }
    let (kind, item) = if wizard {
        ("form-steps", "form-step")
    } else {
        ("form-tabs", "form-tab")
    };
    let mut parts = Block::new(kind);
    for (view, part) in steps {
        parts.children.push(part.wrapped(item, view));
    }
    blocks.push(parts);
    blocks
}

/// The blocks of a step, or of the form outside its steps: those above its tabs, and its tabs.
#[derive(Default)]
struct Part<'a> {
    above: Content,
    tabs: Vec<(&'a crate::form::PartView, Content)>,
}

/// Blocks with the names of the fields among them; whether the last block is a section, which
/// a fieldset run after it goes into.
#[derive(Default)]
struct Content {
    blocks: Vec<Block>,
    fields: Vec<&'static str>,
    in_section: bool,
}

impl<'a> Part<'a> {
    fn add(&mut self, run: Run<'a>) {
        if let Some(tab) = run.tab {
            self.tabs.push((tab, Content::default()));
        }
        let content = match self.tabs.last_mut() {
            Some((_, content)) => content,
            None => &mut self.above,
        };
        content.add(run);
    }

    fn is_empty(&self) -> bool {
        self.above.blocks.is_empty() && self.tabs.iter().all(|(_, content)| content.blocks.is_empty())
    }

    /// Its blocks: those above its tabs, then its tabs.
    fn blocks(self) -> Vec<Block> {
        let mut blocks = self.above.blocks;
        let tabs: Vec<_> = self
            .tabs
            .into_iter()
            .filter(|(_, content)| !content.blocks.is_empty())
            .collect();
        if tabs.is_empty() {
            return blocks;
        }
        let mut strip = Block::new("form-tabs");
        for (view, content) in tabs {
            strip.children.push(content.wrapped("form-tab", view));
        }
        blocks.push(strip);
        blocks
    }

    /// Its blocks as one tab or step of `kind`, named by `view`.
    fn wrapped(self, kind: &'static str, view: &crate::form::PartView) -> Block {
        let mut fields = self.above.fields.clone();
        fields.extend(self.tabs.iter().flat_map(|(_, content)| content.fields.iter().copied()));
        let content = Content {
            blocks: self.blocks(),
            fields,
            in_section: false,
        };
        content.wrapped(kind, view)
    }
}

impl Content {
    fn add(&mut self, run: Run<'_>) {
        self.fields.extend(run.fields.iter().copied());
        let Some(mut block) = run.grid else {
            return;
        };
        if let Some(legend) = run.legend {
            let mut fieldset = Block::new("fieldset");
            fieldset.set("legend", legend);
            fieldset.children.push(block);
            block = fieldset;
        }
        if run.heading.is_some() || run.description.is_some() {
            let mut wrapper = Block::new("section");
            if let Some(heading) = run.heading {
                wrapper.set("heading", heading);
            }
            if let Some(description) = run.description {
                wrapper.set("description", description);
            }
            if run.collapsible {
                wrapper.set("collapsible", true);
                wrapper.set("collapsed", run.collapsed);
                wrapper.set("fields", run.fields);
            }
            if run.aside {
                wrapper.set("aside", true);
            }
            wrapper.children.push(block);
            self.blocks.push(wrapper);
            self.in_section = true;
            return;
        }
        if let (Some(_), true, Some(last)) = (run.legend, self.in_section, self.blocks.last_mut()) {
            // A fieldset after a section's first fields: in that section, which opens when one
            // of the fieldset's fields has an error, as when one of its own has.
            if let Some(Value::Array(fields)) = last.props.get_mut("fields") {
                fields.extend(run.fields.into_iter().map(Value::from));
            }
            last.children.push(block);
            return;
        }
        self.blocks.push(block);
        self.in_section = false;
    }

    /// Its blocks as one tab or step of `kind`, named by `view`, with the names of its fields.
    fn wrapped(self, kind: &'static str, view: &crate::form::PartView) -> Block {
        let mut block = Block::new(kind);
        block.set("label", view.label.clone());
        if let Some(icon) = view.icon {
            block.hold("icon", &icon);
        }
        if let Some(description) = &view.description {
            block.set("description", description.clone());
        }
        block.set("fields", self.fields);
        block.children = self.blocks;
        block
    }
}

/// The grid of a run of fields, with the blocks the form put among them.
fn form_grid(section: &crate::form::SectionView, columns: u8) -> Block {
    let mut grid = Block::new("form-grid");
    grid.set("columns", section.columns.unwrap_or(columns));
    let mut placed = section.blocks.iter().peekable();
    for (at, field) in section.fields.iter().enumerate() {
        while let Some((_, block)) = placed.next_if(|(before, _)| *before == at) {
            grid.children.push(among_fields(block));
        }
        let mut block = Block::new("field");
        block.hold("field", field);
        grid.children.push(block);
    }
    for (_, block) in placed {
        grid.children.push(among_fields(block));
    }
    grid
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
    ("chart", &["heading"]),
    ("progress", &["label"]),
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
    if kind == "chart"
        && let Some(Value::Array(all)) = props.get_mut("series")
    {
        for series in all {
            translate_text(series.get_mut("label"), names);
        }
    }
    let rows = match kind {
        "steps" => Some("steps"),
        "waterfall" => Some("bars"),
        _ => None,
    };
    if let Some(rows) = rows
        && let Some(Value::Array(steps)) = props.get_mut(rows)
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
    Section, Grid, Row, Card, Heading, Text, Button, Badge, Callout, EmptyState, Stat, Detail, Steps, Shortcuts, Live, Progress, Template, Chart<T, K, S>, RecordList<R>, DataTable<S>, Waterfall, Code, JsonView, HtmlPreview
);
into_block!(
    Section,
    Grid,
    Row,
    Card,
    Heading,
    Text,
    Button,
    Badge,
    Callout,
    EmptyState,
    Stat,
    Detail,
    Steps,
    Shortcuts,
    Live,
    Progress,
    Template,
    Waterfall,
    Code,
    JsonView,
    HtmlPreview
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
            .span(Columns::Two)
            .visible_from(Screen::Tablet)
            .hidden_on(Screen::Wide)
            .class("promo")
            .into();
        assert_eq!(
            block.style,
            "padding: var(--nv-space-7); margin-block-start: 20px; width: 32rem; "
        );
        assert_eq!(block.span.as_deref(), Some("2"));
        assert_eq!((block.from, block.hide_on), (Some("md"), Some("wide")));
        assert_eq!(block.class, "promo ");
    }

    #[test]
    #[should_panic(expected = "the class `promo \"><script>` holds a character a class can't")]
    fn a_class_with_other_characters_is_refused_in_a_debug_build() {
        let _ = Card::new().class("promo \"><script>");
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

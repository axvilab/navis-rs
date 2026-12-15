//! Blocks that act or tell: Button, Badge, Callout and EmptyState.

use super::*;

/// A button: `Button::link("All orders", navis::url::list::<Orders>())`.
#[derive(Clone, Debug)]
#[must_use]
pub struct Button(pub(super) Block);

impl Button {
    /// A button with this label that does nothing by itself, for the page's own script.
    pub fn new(label: impl Into<String>) -> Self {
        let mut block = Block::new("button");
        block.set("label", label.into());
        Self(block)
    }

    /// A button with this label that leads to `url`: a [`PanelAddress`](crate::PanelAddress) from
    /// [`navis::url`](crate::url), or a string for a link out of the panel.
    pub fn link(label: impl Into<String>, url: impl Into<String>) -> Self {
        let mut button = Self::new(label);
        button.0.set_link("href", url.into());
        button
    }

    /// A button that runs the row action `name` of its resource on `record`, on any page of
    /// blocks or in a notice ([`Notice::actions`](crate::Notice::actions)):
    ///
    /// ```ignore
    /// Button::action(UNARCHIVE, &order).label("Undo")
    /// ```
    ///
    /// It says what the action's own button says until [`label`](Self::label) says otherwise.
    /// The click goes to the action's own address, where everything is asked again: the
    /// resource's scope and policy, the action's `allowed`, its question and its form. It comes
    /// back to the page the button was on.
    ///
    /// It shows as the action's own button does: not where the user may not run the action, and
    /// disabled, with the reason, where the refusal gives one. An action its resource doesn't list, or
    /// lists as a bulk one, stops the page in a debug build; a release build draws no button and
    /// logs it.
    pub fn action<R: crate::Resource>(name: crate::ActionName<R>, record: &R::Model) -> Self {
        let mut block = Block::new("button");
        block.set(
            "action",
            serde_json::json!({
                "resource": R::SLUG,
                "name": name.slug(),
                "key": crate::table::list::key_of(record),
            }),
        );
        Self(block)
    }

    /// What it says, translated like any caption.
    pub fn label(mut self, text: impl Into<String>) -> Self {
        self.0.set("label", text.into());
        self
    }

    /// The button as a notice keeps it: small, outlined and neutral unless it says otherwise.
    pub(crate) fn in_notice(mut self) -> Value {
        for (name, value) in [
            ("size", Size::Small.as_str()),
            ("look", Look::Outline.as_str()),
            ("color", Color::Neutral.as_str()),
        ] {
            if !self.0.props.contains_key(name) {
                self.0.set(name, value);
            }
        }
        serde_json::to_value(self.0).unwrap_or_default()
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

    /// Its link opens in a new tab.
    pub fn new_tab(mut self) -> Self {
        self.0.set("new_tab", true);
        self
    }

    /// A question asked before it goes on.
    pub fn confirm(mut self, question: impl Into<String>) -> Self {
        self.0.set("confirm", question.into());
        self
    }

    /// Shown but can't be pressed; from data, `.when(!order.can_ship(), Button::disabled)`.
    pub fn disabled(mut self) -> Self {
        self.0.set("disabled", true);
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
pub struct Badge(pub(super) Block);

impl Badge {
    /// A badge of this text or value, neutral: `Badge::new("Paid")`, `Badge::new(product.stock)`.
    pub fn new(text: impl std::fmt::Display) -> Self {
        let mut block = Block::new("badge");
        block.set("text", text.to_string());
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
    pub fn dot(mut self) -> Self {
        self.0.set("dot", true);
        self
    }

    /// Where a click on it leads.
    pub fn link(mut self, url: impl Into<String>) -> Self {
        self.0.set_link("link", url.into());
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
pub struct Callout(pub(super) Block);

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

    /// A button closes it for this page view; without the script too.
    pub fn dismissible(mut self) -> Self {
        self.0.set("dismissible", true);
        self
    }
}

/// The resources of the menu the user may see, each a card with how many records they see and, when
/// they may create one, a button to: what the panel's own dashboard shows, for a dashboard of the
/// application's:
///
/// ```ignore
/// Page::new("Today in the shop").add(Shortcuts::new())
/// ```
///
/// One count query for each resource, the same as on the panel's dashboard.
#[derive(Clone, Debug)]
#[must_use]
pub struct Shortcuts(pub(super) Block);

impl Shortcuts {
    /// The shortcuts, in the menu's order.
    #[allow(clippy::new_without_default, reason = "a block is made by `new`, as the others are")]
    pub fn new() -> Self {
        Self(Block::new("shortcuts"))
    }
}

/// Nothing here yet: an icon, a heading, what to do next.
#[derive(Clone, Debug)]
#[must_use]
pub struct EmptyState(pub(super) Block);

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
    pub fn compact(mut self) -> Self {
        self.0.set("compact", true);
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

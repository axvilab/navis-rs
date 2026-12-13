//! The words every part of the panel uses for how things look: a table's column, a form's
//! field, a block of a page and the theme all say a colour, a width or a size the same way.
//!
//! A named step comes first (`Width::Medium`, `Height::Large`); an exact length is the
//! exception, and numbers appear only in [`Length`]:
//!
//! ```
//! use navis::{Height, Length, Width};
//!
//! let column = Width::Fr(2);
//! let logo = Height::exact(Length::px(32));
//! let dialog = Width::exact(Length::rem(30.0));
//! # let _ = (column, logo, dialog);
//! ```

use crate::form::Columns;

/// What a colour means, wherever the panel shows one: a badge, a button, an icon, a notice. The
/// theme decides which colour each is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[non_exhaustive]
pub enum Color {
    /// Neither good nor bad: plain badges, quiet buttons. The panel's greys come from it.
    #[default]
    Neutral,
    /// The panel's accent colour.
    Primary,
    /// Good: active, paid, published.
    Success,
    /// Needs attention: pending, low stock.
    Warning,
    /// Bad: failed, cancelled, out of stock.
    Danger,
    /// Informational.
    Info,
    /// The old name of [`Color::Neutral`].
    #[deprecated(since = "0.3.0", note = "use `Color::Neutral`")]
    Gray,
}

impl Color {
    #[allow(deprecated)]
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Neutral | Self::Gray => "gray",
            Self::Primary => "primary",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
            Self::Info => "info",
        }
    }
}

/// A length: `Length::px(32)`, `Length::rem(2.0)` or `Length::percent(50)`. It is the one place
/// a number of pixels or rem is written; everything else takes a [`Width`] or a [`Height`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Length(Unit);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Unit {
    Px(u16),
    /// Hundredths of a rem, so a length compares exactly.
    Rem(u32),
    Percent(u8),
}

impl Length {
    /// This many pixels.
    #[must_use]
    pub const fn px(pixels: u16) -> Self {
        Self(Unit::Px(pixels))
    }

    /// This many rem: the panel's text size, so the length grows with it.
    ///
    /// # Panics
    ///
    /// When `rem` is below zero or not a number. In a `const` that is a compile error:
    /// `const DIALOG: Length = Length::rem(30.0);`.
    #[must_use]
    #[track_caller]
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    pub const fn rem(rem: f32) -> Self {
        // `f32` has no type for "a number, not below zero", and a wrapper would cost every
        // call; a length is written as a literal, so the check is at the call, compile time in
        // a `const`.
        assert!(
            rem.is_finite() && rem >= 0.0,
            "Navis: `Length::rem(..)` takes a number of rem, zero or more"
        );
        Self(Unit::Rem((rem * 100.0 + 0.5) as u32))
    }

    /// This share of the room it is in: `Length::percent(50)`; more than 100 is more than the
    /// room, as for a picture's height.
    #[must_use]
    pub const fn percent(percent: u8) -> Self {
        Self(Unit::Percent(percent))
    }

    /// The length in CSS.
    pub(crate) fn css(self) -> String {
        match self.0 {
            Unit::Px(pixels) => format!("{pixels}px"),
            Unit::Rem(hundredths) => format!("{}rem", f64::from(hundredths) / 100.0),
            Unit::Percent(percent) => format!("{percent}%"),
        }
    }

    pub(crate) const fn is_percent(self) -> bool {
        matches!(self.0, Unit::Percent(_))
    }
}

/// How wide something is: a page's content, a dialog, a table's column, a block. The named
/// widths mean what suits the thing they size: a `Medium` column is narrower than a `Medium`
/// page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Width {
    /// As wide as what it holds. For a column: and a share of the room to spare.
    Auto,
    /// A share of the room to spare among the columns that take one: `Fr(2)` takes twice what
    /// `Fr(1)`, or a column of text, does.
    Fr(u8),
    /// Narrow for what it is.
    Narrow,
    /// Medium for what it is.
    Medium,
    /// Wide for what it is.
    Wide,
    /// All the room there is.
    Full,
    /// Exactly this: `Width::exact(Length::px(480))`.
    Exact(Length),
    /// The old way to write `Width::exact(Length::rem(..))`.
    #[deprecated(since = "0.3.0", note = "use `Width::exact(Length::rem(..))`")]
    Rem(u16),
    /// The old way to write `Width::exact(Length::percent(..))`.
    #[deprecated(since = "0.3.0", note = "use `Width::exact(Length::percent(..))`")]
    Percent(u8),
}

impl Width {
    /// Exactly this length.
    #[must_use]
    pub const fn exact(length: Length) -> Self {
        Self::Exact(length)
    }

    /// The length it names, its deprecated forms read as `Exact`.
    #[allow(deprecated)]
    pub(crate) fn length(self) -> Option<Length> {
        match self {
            Self::Exact(length) => Some(length),
            Self::Rem(rem) => Some(Length::rem(f32::from(rem))),
            Self::Percent(percent) => Some(Length::percent(percent)),
            _ => None,
        }
    }

    /// The width in CSS where the named widths mean `steps` (narrow, medium, wide, full).
    pub(crate) fn css(self, steps: [&str; 4]) -> Option<String> {
        match self {
            Self::Narrow => Some(steps[0].to_owned()),
            Self::Medium => Some(steps[1].to_owned()),
            Self::Wide => Some(steps[2].to_owned()),
            Self::Full => Some(steps[3].to_owned()),
            _ => self.length().map(Length::css),
        }
    }
}

impl From<Length> for Width {
    fn from(length: Length) -> Self {
        Self::Exact(length)
    }
}

/// How high something is: a logo, a chart, a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Height {
    /// Small for what it is.
    Small,
    /// Medium for what it is.
    Medium,
    /// Large for what it is.
    Large,
    /// Exactly this: `Height::exact(Length::px(32))`.
    Exact(Length),
}

impl Height {
    /// Exactly this length.
    #[must_use]
    pub const fn exact(length: Length) -> Self {
        Self::Exact(length)
    }

    /// The height in CSS where the named heights mean `steps` (small, medium, large).
    pub(crate) fn css(self, steps: [&str; 3]) -> Option<String> {
        match self {
            Self::Small => Some(steps[0].to_owned()),
            Self::Medium => Some(steps[1].to_owned()),
            Self::Large => Some(steps[2].to_owned()),
            Self::Exact(length) => Some(length.css()),
        }
    }
}

impl From<Length> for Height {
    fn from(length: Length) -> Self {
        Self::Exact(length)
    }
}

/// Where text or a value sits across its room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Align {
    /// Left in left-to-right languages.
    Start,
    /// Centred.
    Center,
    /// Right in left-to-right languages. Numbers and money sit here unless told otherwise.
    End,
}

impl Align {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
        }
    }
}

/// A screen, by the device it most often is: the narrowest window from which something shows,
/// for [`visible_from`](crate::Table::visible_from).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Screen {
    /// Every window, a phone's too.
    Phone,
    /// 48rem (768 px) and wider: a tablet held upright.
    Tablet,
    /// 64rem (1024 px) and wider: a tablet on its side, a small laptop.
    Laptop,
    /// 80rem (1280 px) and wider.
    Desktop,
    /// 96rem (1536 px) and wider.
    Wide,
    /// 40rem (640 px) and wider: past a phone held upright.
    #[deprecated(since = "0.3.0", note = "use `Screen::Tablet` (768 px) or `Screen::Phone`")]
    Small,
    /// The old name of [`Screen::Tablet`].
    #[deprecated(since = "0.3.0", note = "use `Screen::Tablet`")]
    Medium,
    /// The old name of [`Screen::Laptop`].
    #[deprecated(since = "0.3.0", note = "use `Screen::Laptop`")]
    Large,
    /// The old name of [`Screen::Desktop`].
    #[deprecated(since = "0.3.0", note = "use `Screen::Desktop`")]
    ExtraLarge,
}

impl Screen {
    /// The breakpoint's name in `navis.css`, `None` for every window.
    #[allow(deprecated)]
    pub(crate) const fn as_str(self) -> Option<&'static str> {
        match self {
            Self::Phone => None,
            Self::Small => Some("sm"),
            Self::Tablet | Self::Medium => Some("md"),
            Self::Laptop | Self::Large => Some("lg"),
            Self::Desktop | Self::ExtraLarge => Some("xl"),
            Self::Wide => Some("2xl"),
        }
    }
}

/// What a button shows: its icon, its label, or both. A button without an icon shows its label
/// whatever this says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ButtonContent {
    /// The icon alone, its label in a tooltip and for screen readers.
    #[default]
    Icon,
    /// The label alone.
    Label,
    /// The icon, and the label beside it.
    IconAndLabel,
}

/// How big something is for what it is: a button, a badge, a heading, a figure.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Size {
    /// Smaller than usual.
    Small,
    /// The usual size.
    #[default]
    Medium,
    /// Larger than usual.
    Large,
}

impl Size {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Small => "sm",
            Self::Medium => "md",
            Self::Large => "lg",
        }
    }
}

/// A space: a padding, a margin or the gap between blocks, a step of the panel's spacing
/// scale, so spaces line up across screens and follow the user's density.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Space {
    /// No space.
    None,
    /// 4 px.
    ExtraSmall,
    /// 8 px.
    Small,
    /// 12 px.
    Medium,
    /// 16 px.
    Large,
    /// 24 px.
    ExtraLarge,
    /// Exactly this: `Space::exact(Length::px(20))`.
    Exact(Length),
}

impl Space {
    /// Exactly this length.
    #[must_use]
    pub const fn exact(length: Length) -> Self {
        Self::Exact(length)
    }

    /// The space in CSS.
    pub(crate) fn css(self) -> Option<String> {
        match self {
            Self::None => Some("0".to_owned()),
            Self::ExtraSmall => Some("var(--nv-space-2)".to_owned()),
            Self::Small => Some("var(--nv-space-4)".to_owned()),
            Self::Medium => Some("var(--nv-space-6)".to_owned()),
            Self::Large => Some("var(--nv-space-7)".to_owned()),
            Self::ExtraLarge => Some("var(--nv-space-9)".to_owned()),
            Self::Exact(length) => Some(length.css()),
        }
    }
}

impl From<Length> for Space {
    fn from(length: Length) -> Self {
        Self::Exact(length)
    }
}

/// How many of its grid's or section's columns a block, a form's field or a record's detail
/// takes: `.span(Columns::Two)`, as a [`Columns`] is one, or `.span(Span::Full)`. On a phone
/// every one takes the whole row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Span {
    /// This many columns.
    Columns(Columns),
    /// The whole row.
    Full,
}

impl From<Columns> for Span {
    fn from(columns: Columns) -> Self {
        Self::Columns(columns)
    }
}

impl Span {
    /// Sets a field's or a detail's width: `columns` for a number of them, `wide` for the whole
    /// row, which wins over any number.
    pub(crate) fn apply(self, columns: &mut Option<Columns>, wide: &mut bool) {
        match self {
            Self::Columns(count) => *columns = Some(count),
            Self::Full => *wide = true,
        }
    }
}

/// How a button or a badge is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Look {
    /// Filled with its colour: the main thing to do.
    #[default]
    Solid,
    /// A light tint of its colour.
    Soft,
    /// A line around it.
    Outline,
    /// Text alone, until the pointer rests on it.
    Plain,
}

impl Look {
    /// The variant `navis.css` draws.
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Soft => "soft",
            Self::Outline => "outlined",
            Self::Plain => "ghost",
        }
    }
}

/// How heavy text is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Weight {
    /// Normal text.
    #[default]
    Regular,
    /// A little heavier.
    Medium,
    /// Bold.
    Bold,
}

impl Weight {
    pub(crate) const fn css(self) -> u16 {
        match self {
            Self::Regular => 400,
            Self::Medium => 550,
            Self::Bold => 700,
        }
    }
}

/// How blocks are laid along a row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Justify {
    /// From the start: left in left-to-right languages.
    #[default]
    Start,
    /// In the middle.
    Center,
    /// At the end.
    End,
    /// The first at the start, the last at the end, the room shared between them.
    Between,
}

impl Justify {
    pub(crate) const fn css(self) -> &'static str {
        match self {
            Self::Start => "flex-start",
            Self::Center => "center",
            Self::End => "flex-end",
            Self::Between => "space-between",
        }
    }
}

/// A side: before or after, in the language's direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Side {
    /// Before: left in left-to-right languages.
    #[default]
    Start,
    /// After.
    End,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_are_written_in_css() {
        assert_eq!(Length::px(32).css(), "32px");
        assert_eq!(Length::rem(2.5).css(), "2.5rem");
        assert_eq!(Length::percent(50).css(), "50%");
        assert_eq!(Length::px(0).css(), "0px");
        assert_eq!(Length::rem(0.0).css(), "0rem");
        assert_eq!(Length::percent(0).css(), "0%");
        assert_eq!(Length::percent(150).css(), "150%");
    }

    #[test]
    #[should_panic(expected = "takes a number of rem, zero or more")]
    fn a_length_below_zero_is_refused() {
        let _ = Length::rem(-1.0);
    }

    #[test]
    #[allow(deprecated)]
    fn the_old_names_still_mean_the_same() {
        assert_eq!(
            Width::Rem(12).css(["", "", "", ""]),
            Width::exact(Length::rem(12.0)).css(["", "", "", ""])
        );
        assert_eq!(Screen::Medium.as_str(), Screen::Tablet.as_str());
        assert_eq!(Color::Gray.as_str(), Color::Neutral.as_str());
        assert_eq!(Width::Medium.css(["a", "b", "c", "d"]).as_deref(), Some("b"));
        assert_eq!(Height::Large.css(["s", "m", "l"]).as_deref(), Some("l"));
    }
}

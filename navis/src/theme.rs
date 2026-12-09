//! How the panel looks: its colours, fonts, corners, spacing and width, set in one place and
//! sent as CSS variables, with no build step.
//!
//! ```
//! use navis::theme::{ContentWidth, Font, Gray, Mode, Palette, Radius, Rgb, Spacing, Theme};
//!
//! let theme = Theme::new()
//!     .palette(Palette::new().primary(Rgb::hex("#2563eb")).gray(Gray::Neutral))
//!     .font(Font::local("Inter", "/fonts/inter.woff2"))
//!     .radius(Radius::Round)
//!     .spacing(Spacing::Airy)
//!     .content_width(ContentWidth::Medium)
//!     .default_mode(Mode::Dark)
//!     .stylesheet("/css/admin.css");
//! # let _ = theme;
//! ```
//!
//! Anything the theme doesn't cover is a `--nv-*` variable of `navis.css` that the
//! application's own stylesheet may set.

use std::fmt::Write as _;

/// The look of a panel: [`Panel::theme`](crate::Panel::theme).
#[derive(Clone, Debug, Default)]
pub struct Theme {
    palette: Palette,
    font: Option<Font>,
    mono: Option<Font>,
    radius: Radius,
    spacing: Spacing,
    width: ContentWidth,
    mode: Mode,
    stylesheets: Vec<String>,
}

impl Theme {
    /// Navis's own look.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The colours.
    #[must_use]
    pub fn palette(mut self, palette: Palette) -> Self {
        self.palette = palette;
        self
    }

    /// The font of the panel's text; the system's by default.
    #[must_use]
    pub fn font(mut self, font: Font) -> Self {
        self.font = Some(font);
        self
    }

    /// The font of code and other fixed-width text; the system's by default.
    #[must_use]
    pub fn mono_font(mut self, font: Font) -> Self {
        self.mono = Some(font);
        self
    }

    /// How round corners are.
    #[must_use]
    pub const fn radius(mut self, radius: Radius) -> Self {
        self.radius = radius;
        self
    }

    /// How much room every gap, padding and margin takes.
    #[must_use]
    pub const fn spacing(mut self, spacing: Spacing) -> Self {
        self.spacing = spacing;
        self
    }

    /// How wide a page's content grows on a wide screen.
    #[must_use]
    pub const fn content_width(mut self, width: ContentWidth) -> Self {
        self.width = width;
        self
    }

    /// The theme a user sees until they pick one, and the only one when the panel doesn't let
    /// them: as their system says by default.
    #[must_use]
    pub const fn default_mode(mut self, mode: Mode) -> Self {
        self.mode = mode;
        self
    }

    /// A stylesheet of the application's own, linked after `navis.css`, such as
    /// `/css/admin.css`. Several may be added; they load in that order.
    #[must_use]
    pub fn stylesheet(mut self, url: impl Into<String>) -> Self {
        self.stylesheets.push(url.into());
        self
    }

    pub(crate) const fn mode(&self) -> Mode {
        self.mode
    }

    pub(crate) fn stylesheets(&self) -> &[String] {
        &self.stylesheets
    }

    /// The CSS that sets the theme's variables, empty for Navis's own look; or what is wrong
    /// with a value the application gave.
    pub(crate) fn css(&self) -> Result<String, String> {
        for url in &self.stylesheets {
            safe_url(url)?;
        }
        let mut light = String::new();
        let mut dark = String::new();
        let mut faces = String::new();
        self.palette.write(&mut light, &mut dark)?;
        for (font, variable, fallback) in [(&self.font, "--nv-font", SANS), (&self.mono, "--nv-mono", MONO)] {
            if let Some(Font::Local { family, url }) = font {
                safe_family(family)?;
                safe_url(url)?;
                let _ = write!(
                    faces,
                    "@font-face{{font-family:\"{family}\";src:url(\"{url}\");font-weight:100 900;font-display:swap}}"
                );
                let _ = write!(light, "{variable}:\"{family}\",{fallback};");
            }
        }
        if let Some([small, medium, large]) = self.radius.steps() {
            let _ = write!(
                light,
                "--nv-r-sm:{small}rem;--nv-r-md:{medium}rem;--nv-r-lg:{large}rem;"
            );
        }
        if let Some(factor) = self.spacing.factor() {
            for (step, rem) in SPACE.iter().enumerate() {
                let _ = write!(light, "--nv-space-{}:{}rem;", step + 1, round(rem * factor));
            }
        }
        if let Some(width) = self.width.css() {
            let _ = write!(light, "--nv-content:{width};");
        }
        let mut css = faces;
        if !light.is_empty() {
            let _ = write!(css, ":root{{{light}}}");
        }
        if !dark.is_empty() {
            let _ = write!(css, ":root[data-theme=\"dark\"]{{{dark}}}");
        }
        Ok(css)
    }
}

/// The panel's colours: its accent, the colours of its tones, and its greys.
#[derive(Clone, Debug, Default)]
pub struct Palette {
    primary: Option<Rgb>,
    success: Option<Rgb>,
    warning: Option<Rgb>,
    danger: Option<Rgb>,
    info: Option<Rgb>,
    gray: Gray,
}

impl Palette {
    /// Navis's own colours.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The accent: primary buttons, the current menu item, links.
    #[must_use]
    pub fn primary(mut self, color: Rgb) -> Self {
        self.primary = Some(color);
        self
    }

    /// Good: active, paid, published.
    #[must_use]
    pub fn success(mut self, color: Rgb) -> Self {
        self.success = Some(color);
        self
    }

    /// Needs attention: pending, low stock.
    #[must_use]
    pub fn warning(mut self, color: Rgb) -> Self {
        self.warning = Some(color);
        self
    }

    /// Bad, and what can't be undone: failed, delete.
    #[must_use]
    pub fn danger(mut self, color: Rgb) -> Self {
        self.danger = Some(color);
        self
    }

    /// Informational.
    #[must_use]
    pub fn info(mut self, color: Rgb) -> Self {
        self.info = Some(color);
        self
    }

    /// The greys of surfaces, lines and quiet text.
    #[must_use]
    pub const fn gray(mut self, gray: Gray) -> Self {
        self.gray = gray;
        self
    }

    fn write(&self, light: &mut String, dark: &mut String) -> Result<(), String> {
        if let Some(primary) = &self.primary {
            let _ = write!(light, "--nv-brand:{};", primary.css()?);
        }
        for (name, color) in [
            ("success", &self.success),
            ("warning", &self.warning),
            ("danger", &self.danger),
            ("info", &self.info),
        ] {
            let Some(color) = color else { continue };
            let color = color.css()?;
            // The soft background and the text are mixed from the tone and the theme's own
            // surface and ink, so one colour reads in both themes.
            let _ = write!(
                light,
                "--nv-{name}-solid:{color};--nv-{name}:{color};\
                 --nv-{name}-bg:color-mix(in oklab,{color} var(--nv-tint-bg),var(--nv-surface));\
                 --nv-{name}-fg:color-mix(in oklab,{color} var(--nv-tint-fg),var(--nv-ink));\
                 --nv-{name}-soft:var(--nv-{name}-bg);"
            );
            let _ = write!(
                dark,
                "--nv-{name}:color-mix(in oklab,{color} 70%,white);\
                 --nv-{name}-bg:color-mix(in oklab,{color} var(--nv-tint-bg),var(--nv-surface));\
                 --nv-{name}-fg:color-mix(in oklab,{color} var(--nv-tint-fg),var(--nv-ink));\
                 --nv-{name}-soft:var(--nv-{name}-bg);"
            );
        }
        if let Some((light_greys, dark_greys)) = self.gray.values() {
            write_greys(light, light_greys);
            write_greys(dark, dark_greys);
        }
        Ok(())
    }
}

/// A colour: `Rgb::hex("#fc3820")` or `Rgb::new(252, 56, 32)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgb(Result<(u8, u8, u8), String>);

impl Rgb {
    /// A colour from its red, green and blue.
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self(Ok((red, green, blue)))
    }

    /// A colour written `#rgb` or `#rrggbb`. One written otherwise stops the panel at start,
    /// saying which.
    #[must_use]
    pub fn hex(hex: &str) -> Self {
        let digits = hex.strip_prefix('#').unwrap_or(hex);
        let long: String = match digits.len() {
            3 => digits.chars().flat_map(|digit| [digit, digit]).collect(),
            6 => digits.to_owned(),
            _ => String::new(),
        };
        let part = |at: usize| long.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match (part(0), part(2), part(4)) {
            (Some(red), Some(green), Some(blue)) => Self::new(red, green, blue),
            _ => Self(Err(format!("the colour `{hex}` isn't written `#rgb` or `#rrggbb`"))),
        }
    }

    fn css(&self) -> Result<String, String> {
        self.0
            .as_ref()
            .map(|(red, green, blue)| format!("#{red:02x}{green:02x}{blue:02x}"))
            .map_err(Clone::clone)
    }
}

/// The greys of surfaces, lines and quiet text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Gray {
    /// A cool blue-grey; Navis's own.
    #[default]
    Slate,
    /// Grey with no tint.
    Neutral,
    /// A warm grey, a little toward brown.
    Stone,
}

/// The greys, in order: canvas, surface, second surface, ink, muted text, line, strong line,
/// a grey badge's background and text.
type Greys = [&'static str; 9];

impl Gray {
    const fn values(self) -> Option<(Greys, Greys)> {
        match self {
            Self::Slate => None,
            Self::Neutral => Some((
                [
                    "#f4f4f5", "#ffffff", "#fafafa", "#18181b", "#62626b", "#e4e4e7", "#cfcfd4", "#efeff1", "#48484f",
                ],
                [
                    "#121214", "#1a1a1d", "#202024", "#ececee", "#a1a1a9", "#2c2c31", "#3b3b42", "#2a2a2f", "#c5c5cc",
                ],
            )),
            Self::Stone => Some((
                [
                    "#f5f4f2", "#ffffff", "#faf9f7", "#1c1917", "#6a625b", "#e7e3df", "#d3cdc7", "#f1eeea", "#4f473f",
                ],
                [
                    "#171412", "#1f1b18", "#25211d", "#eeeae6", "#a9a098", "#332d28", "#443c36", "#2e2823", "#cec5bc",
                ],
            )),
        }
    }
}

fn write_greys(css: &mut String, greys: Greys) {
    let names = [
        "canvas",
        "surface",
        "surface-2",
        "ink",
        "muted",
        "line",
        "line-strong",
        "gray-bg",
        "gray-fg",
    ];
    for (name, value) in names.iter().zip(greys) {
        let _ = write!(css, "--nv-{name}:{value};");
    }
}

/// A font.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Font {
    /// The font of the user's system.
    System,
    /// A font file the application serves itself, such as a variable `woff2` with every
    /// weight: the page asks no other host for it.
    Local {
        /// Its name.
        family: String,
        /// Its file's address.
        url: String,
    },
}

impl Font {
    /// A font file the application serves itself: `Font::local("Inter", "/fonts/inter.woff2")`.
    #[must_use]
    pub fn local(family: impl Into<String>, url: impl Into<String>) -> Self {
        Self::Local {
            family: family.into(),
            url: url.into(),
        }
    }
}

/// How round corners are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Radius {
    /// Barely rounded.
    Sharp,
    /// Navis's own.
    #[default]
    Soft,
    /// Clearly rounded.
    Round,
}

impl Radius {
    /// The corners of the three densities, in rem, when not Navis's own.
    const fn steps(self) -> Option<[f32; 3]> {
        match self {
            Self::Sharp => Some([0.1875, 0.25, 0.3125]),
            Self::Soft => None,
            Self::Round => Some([0.625, 0.75, 0.875]),
        }
    }
}

/// How much room every gap, padding and margin takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Spacing {
    /// Closer together.
    Tight,
    /// Navis's own.
    #[default]
    Normal,
    /// More room.
    Airy,
}

impl Spacing {
    const fn factor(self) -> Option<f32> {
        match self {
            Self::Tight => Some(0.85),
            Self::Normal => None,
            Self::Airy => Some(1.2),
        }
    }
}

/// How wide a page's content grows on a wide screen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ContentWidth {
    /// 64 rem.
    Narrow,
    /// 72 rem.
    Medium,
    /// 80 rem; Navis's own.
    #[default]
    Wide,
    /// The whole window.
    Full,
}

impl ContentWidth {
    const fn css(self) -> Option<&'static str> {
        match self {
            Self::Narrow => Some("64rem"),
            Self::Medium => Some("72rem"),
            Self::Wide => None,
            Self::Full => Some("100%"),
        }
    }
}

/// Light or dark.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Mode {
    /// Always light.
    Light,
    /// Always dark.
    Dark,
    /// As the user's system says.
    #[default]
    System,
}

/// The brand's logo in place of its mark and name: [`Panel::logo`](crate::Panel::logo).
#[derive(Clone, Debug, PartialEq)]
pub struct Logo {
    url: String,
    dark: Option<String>,
    height: f32,
}

impl Logo {
    /// The logo's image, such as `/img/logo.svg`, 1.9 rem high.
    #[must_use]
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            dark: None,
            height: 1.9,
        }
    }

    /// Its version for the dark theme.
    #[must_use]
    pub fn dark(mut self, url: impl Into<String>) -> Self {
        self.dark = Some(url.into());
        self
    }

    /// How high it is, in rem.
    #[must_use]
    pub const fn height(mut self, rem: f32) -> Self {
        self.height = rem;
        self
    }

    /// The logo as the layout draws it, or what is wrong with it.
    pub(crate) fn checked(&self) -> Result<(String, Option<String>, String), String> {
        safe_url(&self.url)?;
        if let Some(dark) = &self.dark {
            safe_url(dark)?;
        }
        if !(self.height.is_finite() && self.height > 0.0) {
            return Err(format!(
                "the logo's height `{}` isn't a positive number of rem",
                self.height
            ));
        }
        Ok((
            self.url.clone(),
            self.dark.clone(),
            format!("{}rem", round(self.height)),
        ))
    }
}

/// The spacing scale of `navis.css`, in rem.
const SPACE: [f32; 10] = [0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 1.0, 1.25, 1.5, 2.0];

/// The system fonts behind a local one, as `navis.css` names them.
const SANS: &str = "ui-sans-serif,system-ui,-apple-system,\"Segoe UI\",Roboto,\"Helvetica Neue\",Arial,sans-serif";
const MONO: &str = "ui-monospace,\"SFMono-Regular\",Menlo,Consolas,monospace";

fn round(rem: f32) -> f32 {
    (rem * 1000.0).round() / 1000.0
}

/// A URL that can sit inside `url("…")` and `href="…"`: no quotes, brackets, spaces or
/// backslashes.
pub(crate) fn safe_url(url: &str) -> Result<(), String> {
    let bad = url.is_empty()
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "\"'\\<>(){};".contains(c));
    if bad {
        return Err(format!(
            "the theme's address `{url}` holds a quote, a space or a bracket"
        ));
    }
    Ok(())
}

/// A font's name: letters, digits, spaces and dashes.
fn safe_family(family: &str) -> Result<(), String> {
    let good = !family.trim().is_empty()
        && family
            .chars()
            .all(|c| c.is_alphanumeric() || c == ' ' || c == '-' || c == '_');
    if good {
        Ok(())
    } else {
        Err(format!(
            "the font's name `{family}` may hold only letters, digits, spaces and dashes"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navis_own_look_sends_no_css() {
        assert_eq!(Theme::new().css().as_deref(), Ok(""));
    }

    #[test]
    fn colours_are_read_in_both_forms() {
        assert_eq!(Rgb::hex("#fc3820").css().as_deref(), Ok("#fc3820"));
        assert_eq!(Rgb::hex("#fff").css().as_deref(), Ok("#ffffff"));
        assert!(Rgb::hex("red").css().is_err());
        assert!(Rgb::hex("#12345g").css().is_err());
    }

    #[test]
    fn a_theme_sets_its_variables() {
        let css = Theme::new()
            .palette(
                Palette::new()
                    .primary(Rgb::new(37, 99, 235))
                    .danger(Rgb::hex("#c00"))
                    .gray(Gray::Neutral),
            )
            .font(Font::local("Inter", "/fonts/inter.woff2"))
            .radius(Radius::Round)
            .spacing(Spacing::Airy)
            .content_width(ContentWidth::Full)
            .css()
            .expect("a valid theme");
        for part in [
            "@font-face{font-family:\"Inter\";src:url(\"/fonts/inter.woff2\")",
            "--nv-brand:#2563eb;",
            "--nv-danger-solid:#cc0000;",
            "--nv-font:\"Inter\",ui-sans-serif",
            "--nv-r-md:0.75rem;",
            "--nv-space-7:1.2rem;",
            "--nv-content:100%;",
            "--nv-canvas:#f4f4f5;",
            ":root[data-theme=\"dark\"]{",
        ] {
            assert!(css.contains(part), "{part} in {css}");
        }
    }

    #[test]
    fn nothing_can_break_out_of_the_css() {
        let family = Theme::new().font(Font::local("x\";}</style>", "/f.woff2")).css();
        assert!(family.is_err());
        let url = Theme::new().font(Font::local("Inter", "/f.woff2\")}")).css();
        assert!(url.is_err());
        let sheet = Theme::new().stylesheet("/a.css\" onload=\"x").css();
        assert!(sheet.is_err());
        let colour = Theme::new().palette(Palette::new().info(Rgb::hex("nope"))).css();
        assert_eq!(
            colour,
            Err("the colour `nope` isn't written `#rgb` or `#rrggbb`".to_owned())
        );
    }
}

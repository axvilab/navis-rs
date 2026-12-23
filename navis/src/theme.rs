//! How the panel looks: its colours, fonts, corners, spacing and width, set in one place and
//! sent as CSS variables, with no build step.
//!
//! ```
//! use navis::Width;
//! use navis::theme::{Font, Mode, Radius, Rgb, Theme};
//!
//! let theme = Theme::new()
//!     .primary("#2563eb")
//!     .success(Rgb::new(13, 148, 136))
//!     .neutral("#71717a")
//!     .font(Font::file("Inter", "/fonts/inter.woff2"))
//!     .radius(Radius::Round)
//!     .content_width(Width::Medium)
//!     .default_mode(Mode::Dark)
//!     .stylesheet("/css/admin.css");
//! # let _ = theme;
//! ```
//!
//! Anything the theme doesn't cover is a `--nv-*` variable of `navis.css` that the
//! application's own stylesheet may set.

use std::fmt::Write as _;

use crate::look::{Height, Width};

/// The look of a panel: [`Panel::theme`](crate::Panel::theme).
#[derive(Clone, Debug, Default)]
pub struct Theme {
    palette: Palette,
    font: Option<Font>,
    mono: Option<Font>,
    radius: Radius,
    width: Option<Width>,
    mode: Mode,
    stylesheets: Vec<String>,
}

impl Theme {
    conditional!();

    /// Navis's own look.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The accent: primary buttons, links, and a dark shade of it for the frame. `"#2563eb"`, or an [`Rgb`].
    #[must_use]
    pub fn primary(mut self, color: impl Into<Rgb>) -> Self {
        self.palette.primary = Some(color.into());
        self
    }

    /// Good: active, paid, published.
    #[must_use]
    pub fn success(mut self, color: impl Into<Rgb>) -> Self {
        self.palette.success = Some(color.into());
        self
    }

    /// Needs attention: pending, low stock.
    #[must_use]
    pub fn warning(mut self, color: impl Into<Rgb>) -> Self {
        self.palette.warning = Some(color.into());
        self
    }

    /// Bad, and what can't be undone: failed, delete.
    #[must_use]
    pub fn danger(mut self, color: impl Into<Rgb>) -> Self {
        self.palette.danger = Some(color.into());
        self
    }

    /// Informational.
    #[must_use]
    pub fn info(mut self, color: impl Into<Rgb>) -> Self {
        self.palette.info = Some(color.into());
        self
    }

    /// Neutral: the page, cards, lines, quiet text and plain badges, every shade worked out
    /// from this one grey for both themes. A cool blue-grey by default.
    #[must_use]
    pub fn neutral(mut self, color: impl Into<Rgb>) -> Self {
        self.palette.gray = Some(color.into());
        self
    }

    /// The frame around the page: the menu, at the side or on top, and the pages before the panel.
    /// A dark sea blue by default, or, with [`primary`](Theme::primary) set, a dark shade of it.
    /// Dark or light: what stands on it is white or dark as reads better. A tone in between leaves
    /// both less contrast.
    ///
    /// ```ignore
    /// Theme::new().frame("#f3f6f8") // a light menu
    /// ```
    #[must_use]
    pub fn frame(mut self, color: impl Into<Rgb>) -> Self {
        self.palette.frame = Some(color.into());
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

    /// How wide a page's content grows on a wide screen.
    #[must_use]
    pub fn content_width(mut self, width: impl Into<Width>) -> Self {
        self.width = Some(width.into());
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

    /// Whether the frame is a light one, with dark text on it, in the light theme.
    pub(crate) fn has_light_frame(&self) -> bool {
        self.palette.frame.as_ref().is_some_and(Rgb::is_light)
    }

    /// The CSS that sets the theme's variables, empty for Navis's own look; or what is wrong
    /// with a value the application gave.
    pub(crate) fn css(&self) -> Result<String, String> {
        for url in &self.stylesheets {
            safe_url("the stylesheet", url)?;
        }
        let mut light = String::new();
        let mut dark = String::new();
        let mut faces = String::new();
        self.palette.write(&mut light, &mut dark)?;
        for (font, variable, fallback) in [(&self.font, "--nv-font", SANS), (&self.mono, "--nv-mono", MONO)] {
            if let Some(Font::File { family, url }) = font {
                safe_family(family)?;
                safe_url("the font", url)?;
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
        if let Some(width) = self.width {
            let css = match width {
                Width::Auto | Width::Fr(_) => None,
                _ => width.css(["64rem", "72rem", "80rem", "100%"]),
            };
            let css = css.ok_or_else(|| format!("the content width {width:?} isn't a named width or a length"))?;
            let _ = write!(light, "--nv-content:{css};");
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

/// The colours a theme sets.
#[derive(Clone, Debug, Default)]
struct Palette {
    primary: Option<Rgb>,
    success: Option<Rgb>,
    warning: Option<Rgb>,
    danger: Option<Rgb>,
    info: Option<Rgb>,
    gray: Option<Rgb>,
    frame: Option<Rgb>,
}

impl Palette {
    fn write(&self, light: &mut String, dark: &mut String) -> Result<(), String> {
        if let Some(primary) = &self.primary {
            let _ = write!(light, "--nv-brand:{};", primary.css()?);
        }
        match (&self.frame, &self.primary) {
            (Some(frame), _) => {
                let color = frame.css()?;
                let _ = write!(light, "--nv-frame:{color};");
                if frame.is_light() {
                    let _ = write!(light, "--nv-frame-on:#10242f;");
                    let _ = write!(dark, "--nv-frame-on:#fff;");
                }
                let _ = write!(dark, "--nv-frame:color-mix(in oklab,{color} 12%,#050b0f);");
            }
            // A shade that keeps the hue and is dark enough for white text, whatever the colour.
            (None, Some(primary)) => {
                let color = primary.css()?;
                let _ = write!(light, "--nv-frame:color-mix(in oklab,{color} 36%,#0a1216);");
                let _ = write!(dark, "--nv-frame:color-mix(in oklab,{color} 12%,#050b0f);");
            }
            (None, None) => {}
        }
        if self.frame.is_some() || self.primary.is_some() {
            // A colour of the application's own leaves less room for softer text than Navis's.
            light.push_str("--nv-frame-ink:color-mix(in srgb,var(--nv-frame-on) 86%,var(--nv-frame));");
            light.push_str("--nv-frame-muted:color-mix(in srgb,var(--nv-frame-on) 76%,var(--nv-frame));");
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
        if let Some(gray) = &self.gray {
            let gray = gray.css()?;
            for (name, mix) in GRAY_LIGHT {
                let _ = write!(light, "--nv-{name}:{};", shade(&gray, mix));
            }
            for (name, mix) in GRAY_DARK {
                let _ = write!(dark, "--nv-{name}:{};", shade(&gray, mix));
            }
        }
        Ok(())
    }
}

/// A colour: written `"#fc3820"` where a theme takes one, `Rgb::hex("#fc3820")` in a `const`,
/// or `Rgb::new(252, 56, 32)` when the code works it out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgb(Result<(u8, u8, u8), String>);

impl Rgb {
    /// A colour from its red, green and blue.
    #[must_use]
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self(Ok((red, green, blue)))
    }

    /// A colour written `#rgb` or `#rrggbb`: `const BRAND: Rgb = Rgb::hex("#fc3820");`.
    ///
    /// # Panics
    ///
    /// When it is written otherwise; in a `const` that is a compile error. A text given to the
    /// theme, `"#fc3820"`, is checked at start instead, which says which colour.
    #[must_use]
    #[track_caller]
    pub const fn hex(hex: &str) -> Self {
        match parse_hex(hex) {
            Some((red, green, blue)) => Self::new(red, green, blue),
            None => panic!("Navis: `Rgb::hex(..)` takes a colour written `#rgb` or `#rrggbb`"),
        }
    }

    /// A colour from text, checked at start.
    fn text(hex: &str) -> Self {
        match parse_hex(hex) {
            Some((red, green, blue)) => Self::new(red, green, blue),
            None => Self(Err(format!("the colour `{hex}` isn't written `#rgb` or `#rrggbb`"))),
        }
    }

    /// Whether the frame's dark text (`#10242f`) reads better on it than white, by the contrast of
    /// each (WCAG 2): they are equal at 0.214.
    fn is_light(&self) -> bool {
        let Ok((red, green, blue)) = self.0 else { return false };
        let part = |channel: u8| {
            let value = f64::from(channel) / 255.0;
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(red) + 0.7152 * part(green) + 0.0722 * part(blue) > 0.214
    }

    fn css(&self) -> Result<String, String> {
        self.0
            .as_ref()
            .map(|(red, green, blue)| format!("#{red:02x}{green:02x}{blue:02x}"))
            .map_err(Clone::clone)
    }
}

impl From<&str> for Rgb {
    fn from(hex: &str) -> Self {
        Self::text(hex)
    }
}

impl From<String> for Rgb {
    fn from(hex: String) -> Self {
        Self::text(&hex)
    }
}

/// The red, green and blue of `#rgb` or `#rrggbb`, the `#` optional, or `None`.
const fn parse_hex(hex: &str) -> Option<(u8, u8, u8)> {
    let digits = match hex.as_bytes() {
        [b'#', rest @ ..] => rest,
        all => all,
    };
    let short = digits.len() == 3;
    if !short && digits.len() != 6 {
        return None;
    }
    let mut channels = [0u8; 3];
    let mut at = 0;
    while at < 3 {
        let (high, low) = if short {
            (digits[at], digits[at])
        } else {
            (digits[at * 2], digits[at * 2 + 1])
        };
        let (Some(high), Some(low)) = (hex_digit(high), hex_digit(low)) else {
            return None;
        };
        channels[at] = high * 16 + low;
        at += 1;
    }
    Some((channels[0], channels[1], channels[2]))
}

const fn hex_digit(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

/// How much of the grey goes into each neutral shade, and into what: white or black.
const GRAY_LIGHT: [(&str, (u8, &str)); 10] = [
    ("canvas", (0, "white")),
    ("surface", (0, "white")),
    ("surface-2", (3, "white")),
    ("ink", (22, "black")),
    ("muted", (88, "black")),
    ("line", (17, "white")),
    ("line-strong", (30, "white")),
    ("gray-bg", (11, "white")),
    ("gray-fg", (70, "black")),
    ("gray-solid", (62, "black")),
];
const GRAY_DARK: [(&str, (u8, &str)); 9] = [
    ("canvas", (31, "black")),
    ("surface", (39, "black")),
    ("surface-2", (44, "black")),
    ("ink", (8, "white")),
    ("muted", (62, "white")),
    ("line", (54, "black")),
    ("line-strong", (64, "black")),
    ("gray-bg", (52, "black")),
    ("gray-fg", (42, "white")),
];

/// A shade of `gray`: this much of it mixed into white or black.
fn shade(gray: &str, (percent, into): (u8, &str)) -> String {
    if percent == 0 {
        return into.to_owned();
    }
    format!("color-mix(in oklab,{gray} {percent}%,{into})")
}

/// A font.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Font {
    /// The font of the user's system.
    System,
    /// A font file the application serves itself, such as a variable `woff2` with every
    /// weight: the page asks no other host for it.
    File {
        /// Its name.
        family: String,
        /// Its file's address.
        url: String,
    },
}

impl Font {
    /// A font file the application serves itself: `Font::file("Inter", "/fonts/inter.woff2")`.
    #[must_use]
    pub fn file(family: impl Into<String>, url: impl Into<String>) -> Self {
        Self::File {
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
    height: Height,
}

impl Logo {
    /// The logo's image, such as `/img/logo.svg`, of a medium height.
    #[must_use]
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            dark: None,
            height: Height::Medium,
        }
    }

    /// Its version for the dark theme.
    #[must_use]
    pub fn dark(mut self, url: impl Into<String>) -> Self {
        self.dark = Some(url.into());
        self
    }

    /// How high it is: `Height::Small`, `Medium` or `Large`, or exactly
    /// `.height(Length::px(32))`.
    #[must_use]
    pub fn height(mut self, height: impl Into<Height>) -> Self {
        self.height = height.into();
        self
    }

    /// The logo as the layout draws it, or what is wrong with it.
    pub(crate) fn checked(&self) -> Result<(String, Option<String>, String), String> {
        safe_url("the logo", &self.url)?;
        if let Some(dark) = &self.dark {
            safe_url("the logo for the dark theme", dark)?;
        }
        let height = self
            .height
            .css(["1.5rem", "1.9rem", "2.5rem"])
            .filter(|_| !matches!(self.height, Height::Exact(length) if length.is_percent()))
            .ok_or_else(|| format!("the logo's height {:?} isn't a length in px or rem", self.height))?;
        Ok((self.url.clone(), self.dark.clone(), height))
    }
}

/// The system fonts behind a local one, as `navis.css` names them.
const SANS: &str = "ui-sans-serif,system-ui,-apple-system,\"Segoe UI\",Roboto,\"Helvetica Neue\",Arial,sans-serif";
const MONO: &str = "ui-monospace,\"SFMono-Regular\",Menlo,Consolas,monospace";

/// The address of `what`, such as the logo, when it can sit inside `url("…")` and `href="…"`: no
/// quotes, brackets, spaces or backslashes; else what is wrong with it.
pub(crate) fn safe_url(what: &str, url: &str) -> Result<(), String> {
    if url.is_empty() {
        return Err(format!("the address of {what} is empty"));
    }
    let bad = url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || "\"'\\<>(){};".contains(c));
    if bad {
        return Err(format!(
            "the address of {what}, `{url}`, holds a space, a quote, a bracket, a semicolon or a backslash"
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
        assert_eq!(Rgb::from("fc3820"), Rgb::hex("#fc3820"));
        assert!(Rgb::from("red").css().is_err());
        assert!(Rgb::from("#12345g").css().is_err());
    }

    #[test]
    fn a_theme_sets_its_variables() {
        let css = Theme::new()
            .primary(Rgb::new(37, 99, 235))
            .danger("#c00")
            .neutral("#71717a")
            .font(Font::file("Inter", "/fonts/inter.woff2"))
            .radius(Radius::Round)
            .content_width(Width::Full)
            .css()
            .expect("a valid theme");
        for part in [
            "@font-face{font-family:\"Inter\";src:url(\"/fonts/inter.woff2\")",
            "--nv-brand:#2563eb;",
            "--nv-danger-solid:#cc0000;",
            "--nv-font:\"Inter\",ui-sans-serif",
            "--nv-r-md:0.75rem;",
            "--nv-content:100%;",
            "--nv-canvas:white;",
            ":root[data-theme=\"dark\"]{",
        ] {
            assert!(css.contains(part), "{part} in {css}");
        }
    }

    #[test]
    fn the_frame_follows_the_accent_unless_it_is_given() {
        let css = |theme: Theme| theme.css().expect("a valid theme");
        assert_eq!(css(Theme::new()), "");
        assert!(css(Theme::new().primary("#1f7a4d")).contains("--nv-frame:color-mix(in oklab,#1f7a4d 36%,"));

        let dark = Theme::new().primary("#1f7a4d").frame("#1c1917");
        assert!(!dark.has_light_frame());
        assert!(css(dark.clone()).contains("--nv-frame:#1c1917;"));
        assert!(!css(dark).contains("--nv-frame-on:"));

        // A middle grey: white reads better on it than the frame's dark text.
        assert!(!Theme::new().frame("#777777").has_light_frame());
        assert!(Theme::new().frame("#888888").has_light_frame());

        // Dark text on a light frame, and white again on its dark shade in the dark theme.
        let light = Theme::new().frame("#f3f6f8");
        assert!(light.has_light_frame());
        let light = css(light);
        assert!(
            light.contains(":root{--nv-frame:#f3f6f8;--nv-frame-on:#10242f;--nv-frame-ink:"),
            "{light}"
        );
        assert!(light.contains("[data-theme=\"dark\"]{--nv-frame-on:#fff;"), "{light}");

        assert!(Theme::new().frame("sea").css().is_err());
    }

    #[test]
    fn a_wrong_address_says_whose_it_is() {
        assert_eq!(
            super::safe_url("the favicon", ""),
            Err("the address of the favicon is empty".to_owned())
        );
        assert_eq!(
            super::safe_url("the logo", "/my logo.svg"),
            Err(
                "the address of the logo, `/my logo.svg`, holds a space, a quote, a bracket, a semicolon or a backslash"
                    .to_owned()
            )
        );
        assert_eq!(super::safe_url("the logo", "/logo.svg?v=2"), Ok(()));
    }

    #[test]
    fn nothing_can_break_out_of_the_css() {
        let family = Theme::new().font(Font::file("x\";}</style>", "/f.woff2")).css();
        assert!(family.is_err());
        let url = Theme::new().font(Font::file("Inter", "/f.woff2\")}")).css();
        assert!(url.is_err());
        let sheet = Theme::new().stylesheet("/a.css\" onload=\"x").css();
        assert!(sheet.is_err());
        let colour = Theme::new().info("nope").css();
        assert_eq!(
            colour,
            Err("the colour `nope` isn't written `#rgb` or `#rrggbb`".to_owned())
        );
    }
}

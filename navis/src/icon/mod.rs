//! Icons: every [Lucide](https://lucide.dev) icon as a variant of [`Icon`], plus your
//! own with [`Icon::Custom`].
//!
//! ```
//! use navis::Icon;
//!
//! assert_eq!(Icon::ShoppingCart.name(), Some("shopping-cart"));
//! assert_eq!(Icon::from_name("house"), Some(Icon::House));
//! ```

pub mod alias;
mod lucide;
mod variants;

use std::sync::Arc;

use laravel::view::minijinja::value::{Kwargs, Value};
use laravel::view::minijinja::{Error, ErrorKind};

pub use alias::IconSet;
pub use variants::Icon;

/// How big an icon is, relative to the text around it, so icons follow the panel's
/// density like everything else.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconSize {
    /// Smaller than the text.
    ExtraSmall,
    /// A little smaller than the text.
    Small,
    /// About the text's height.
    #[default]
    Medium,
    /// Larger than the text.
    Large,
    /// Much larger than the text.
    ExtraLarge,
    /// Twice the text's height.
    TwoExtraLarge,
}

impl IconSize {
    #[allow(dead_code)] // read by table columns, which arrive with the tables
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::ExtraSmall => "xs",
            Self::Small => "sm",
            Self::Medium => "md",
            Self::Large => "lg",
            Self::ExtraLarge => "xl",
            Self::TwoExtraLarge => "2xl",
        }
    }
}

/// Which side of the text an icon sits on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum IconPosition {
    /// Before the text.
    #[default]
    Before,
    /// After the text.
    After,
}

impl Icon {
    /// The icon as inline SVG, drawn in the current text colour.
    pub(crate) fn svg(self, class: &str) -> String {
        format!(
            r#"<svg class="{class}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{}</svg>"#,
            self.body()
        )
    }
}

/// The `icon` function for templates: `{{ icon(alias="table.search") }}` for the
/// panel's own icons (which apps can replace), or `{{ icon(name="house") }}` for any
/// Lucide icon; with an optional `class`.
pub(crate) fn icon_function(icons: &Arc<IconSet>, kwargs: &Kwargs) -> Result<Value, Error> {
    let class: Option<&str> = kwargs.get("class")?;
    let alias: Option<&str> = kwargs.get("alias")?;
    let name: Option<&str> = kwargs.get("name")?;
    kwargs.assert_all_used()?;
    let icon = if let Some(alias) = alias {
        icons.get(alias).ok_or_else(|| {
            Error::new(
                ErrorKind::InvalidOperation,
                format!("Navis has no icon named `{alias}`"),
            )
        })?
    } else {
        let name = name.ok_or_else(|| Error::new(ErrorKind::MissingArgument, "icon() needs `name` or `alias`"))?;
        Icon::from_name(name).ok_or_else(|| {
            Error::new(
                ErrorKind::InvalidOperation,
                format!("there is no Lucide icon named `{name}`"),
            )
        })?
    };
    Ok(Value::from_safe_string(
        icon.svg(&crate::html::escape(class.unwrap_or("nv-icon"))),
    ))
}

/// An icon serializes as its Lucide name, such as `"download"`, the value components
/// take; a custom icon has none and serializes as nothing.
impl serde::Serialize for Icon {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.name() {
            Some(name) => serializer.serialize_str(name),
            None => serializer.serialize_none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Icon;

    #[test]
    fn icons_render_as_line_svg() {
        let svg = Icon::House.svg("nv-nav-icon");
        assert!(svg.starts_with(r#"<svg class="nv-nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor""#));
        assert!(svg.contains("<path d=\""));
        assert_eq!(Icon::Custom("<circle cx=\"12\" cy=\"12\" r=\"4\"/>").name(), None);
        assert!(Icon::Custom("<circle/>").svg("x").contains("<circle/>"));
    }

    #[test]
    fn names_and_variants_match_both_ways() {
        for name in ["house", "shopping-cart", "arrow-up-right", "users", "search"] {
            let icon = Icon::from_name(name).unwrap();
            assert_eq!(icon.name(), Some(name));
        }
        assert_eq!(Icon::from_name("no-such-icon"), None);
    }
}

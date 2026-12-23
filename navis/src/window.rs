//! How the window something opens in looks: an action's form, a resource's form, a record.

use serde_json::{Value, json};

use crate::i18n::{Names, unfilled};
use crate::icon::Icon;
use crate::look::Width;

/// How the dialog or drawer something opens in looks: what an action asks
/// ([`Action::window`](crate::Action::window)), a resource's forms
/// ([`Form::window`](crate::Form::window)), a record
/// ([`RecordView::window`](crate::RecordView::window)). What it leaves unsaid stays as the panel
/// draws it.
///
/// ```ignore
/// .window(Window::new().heading("Refund :title").width(Width::Wide).icon(Icon::Wallet))
/// ```
///
/// Where the same opens on a page of its own, as everything does without the script, the page
/// shows the heading, the description and the icon too.
#[derive(Clone, Debug, Default)]
#[must_use = "a window does nothing until `.window(..)` takes it"]
pub struct Window {
    width: Option<Width>,
    heading: Option<String>,
    description: Option<String>,
    icon: Option<Icon>,
    sticky_footer: bool,
}

impl Window {
    /// A window as the panel draws it.
    pub fn new() -> Self {
        Self::default()
    }

    /// How wide it is: [`Width::Narrow`] is 24 rem, [`Width::Medium`] 32, [`Width::Wide`] 48,
    /// [`Width::Full`] the width of the screen, or an exact [`Length`](crate::Length). On a phone one wider than the
    /// screen takes all of it. [`Width::Auto`] and [`Width::Fr`] leave the panel's own width.
    pub fn width(mut self, width: impl Into<Width>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// Its heading, in place of the action's label, "Edit ..." or the record's title; translated
    /// like any caption. `:title` is the record's title, `:label` and `:plural` the resource's
    /// names, and an action's `:count` how many records it runs on. The form for a new record,
    /// which has no title yet, keeps its own heading where this one names `:title`.
    pub fn heading(mut self, text: impl Into<String>) -> Self {
        self.heading = Some(text.into());
        self
    }

    /// What it says under its heading, with the same placeholders.
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// An icon before its heading.
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Keeps the form's buttons in view wherever it shows: a dialog's, a drawer's and those of a
    /// record's form on its page always stay while the form scrolls; with this those of an action's
    /// page and a step's "Next" in a dialog do too, and on a phone they stand above the keyboard. A record's page has no buttons at its foot, so it
    /// changes nothing there.
    pub const fn sticky_footer(mut self) -> Self {
        self.sticky_footer = true;
        self
    }

    /// The first placeholder its texts name that isn't one of `fills`, with the text.
    pub(crate) fn unfilled(&self, fills: &[&str]) -> Option<(&str, &str)> {
        [&self.heading, &self.description]
            .into_iter()
            .flatten()
            .find_map(|text| Some((text.as_str(), unfilled(text, fills)?)))
    }

    /// Whether its heading has the placeholder `name`, so what it stands for is said already.
    pub(crate) fn heading_names(&self, name: &str) -> bool {
        self.heading
            .as_ref()
            .is_some_and(|text| text.to_lowercase().contains(&format!(":{name}")))
    }

    /// What the templates draw of it, its texts in the reader's language with `args` filled in,
    /// in the language's form for `count` records. A text that names what `args` hasn't, the
    /// `:title` of a record still to be created, is left out.
    pub(crate) fn view(&self, names: &Names<'_>, count: i64, args: &[(&str, String)]) -> Value {
        let mut filled: Vec<&str> = args.iter().map(|(name, _)| *name).collect();
        filled.push("count");
        let text = |text: &Option<String>| {
            text.as_deref()
                .filter(|text| unfilled(text, &filled).is_none())
                .map(|text| names.i18n.choice(names.lang, text, count, args))
        };
        // The step of the stylesheet's, and for an exact length the length itself. A narrow one
        // fits a phone; the others take its whole screen.
        let (step, length) = match self.width {
            Some(Width::Narrow) => (Some("sm"), None),
            Some(Width::Medium) => (Some("lg"), None),
            Some(Width::Wide) => (Some("3xl"), None),
            Some(Width::Full) => (Some("screen"), None),
            Some(Width::Exact(length)) if length.fits_a_phone() => (Some("sm"), Some(length.css())),
            Some(Width::Exact(length)) => (Some("3xl"), Some(length.css())),
            _ => (None, None),
        };
        json!({
            "width": step,
            "length": length,
            "heading": text(&self.heading),
            "description": text(&self.description),
            "icon": self.icon,
            "sticky_footer": self.sticky_footer,
        })
    }
}

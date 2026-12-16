//! A section of a form, a page's form or a record's page, and the sections a chain announces;
//! with the tabs, steps and fieldsets around and inside them.

use super::Columns;
use crate::icon::Icon;

/// A section: its heading, description and columns, and whether it folds or sits aside.
#[derive(Clone, Debug, Default)]
pub(crate) struct Section {
    pub heading: String,
    pub description: Option<String>,
    pub columns: Option<Columns>,
    pub collapsible: bool,
    pub collapsed: bool,
    /// Its heading and description beside its values rather than above them.
    pub aside: bool,
}

/// A tab or a step: its label, its icon and the line under it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Part {
    pub label: String,
    pub icon: Option<Icon>,
    pub description: Option<String>,
}

/// Fields boxed together under a legend, inside a section or the form's own grid.
#[derive(Clone, Debug, Default)]
pub(crate) struct Fieldset {
    pub legend: String,
    pub columns: Option<Columns>,
}

/// The step, the tab and the fieldset that start at an item, besides its section.
#[derive(Clone, Debug, Default)]
pub(crate) struct Parts {
    pub step: Option<Part>,
    pub tab: Option<Part>,
    pub fieldset: Option<Fieldset>,
}

impl Parts {
    /// Whether a step, a tab or a fieldset starts.
    pub(crate) const fn any(&self) -> bool {
        self.step.is_some() || self.tab.is_some() || self.fieldset.is_some()
    }
}

/// The container's own columns, and the step, tab, section and fieldset announced, waiting for
/// the field or detail named next. The cursor allows each one's options only right after it, so
/// one is always waiting when they are set.
#[derive(Debug, Default)]
pub(crate) struct Sections {
    /// The container's columns, when it sets them; the panel's otherwise.
    pub columns: Option<Columns>,
    waiting: Option<Section>,
    parts: Parts,
}

impl Sections {
    /// Starts a section at the item named next.
    pub(crate) fn start(&mut self, heading: String) {
        self.waiting = Some(Section {
            heading,
            ..Section::default()
        });
    }

    /// Starts a step at the item named next.
    pub(crate) fn start_step(&mut self, label: String) {
        self.parts.step = Some(Part {
            label,
            ..Part::default()
        });
    }

    /// Starts a tab at the item named next.
    pub(crate) fn start_tab(&mut self, label: String) {
        self.parts.tab = Some(Part {
            label,
            ..Part::default()
        });
    }

    /// Starts a fieldset at the item named next.
    pub(crate) fn start_fieldset(&mut self, legend: String) {
        self.parts.fieldset = Some(Fieldset { legend, columns: None });
    }

    /// The section waiting for its first item, for its options.
    pub(crate) fn waiting(&mut self) -> Option<&mut Section> {
        self.waiting.as_mut()
    }

    /// The line under the heading of the section just started, or else of the step.
    pub(crate) fn describe(&mut self, text: String) {
        if let Some(section) = &mut self.waiting {
            section.description = Some(text);
        } else if let Some(step) = &mut self.parts.step {
            step.description = Some(text);
        }
    }

    /// Lets the user fold the section just started, folded from the start when `collapsed`.
    pub(crate) fn fold(&mut self, collapsed: bool) {
        if let Some(section) = &mut self.waiting {
            section.collapsible = true;
            section.collapsed |= collapsed;
        }
    }

    /// Puts the heading of the section just started beside its items.
    pub(crate) fn set_aside(&mut self) {
        if let Some(section) = &mut self.waiting {
            section.aside = true;
        }
    }

    /// The icon of the tab just started, or else of the step.
    pub(crate) fn icon(&mut self, icon: Icon) {
        if let Some(tab) = &mut self.parts.tab {
            tab.icon = Some(icon);
        } else if let Some(step) = &mut self.parts.step {
            step.icon = Some(icon);
        }
    }

    /// The columns of the fieldset or the section just started, or the container's before its
    /// first item.
    pub(crate) fn columns(&mut self, columns: Columns) {
        if let Some(fieldset) = &mut self.parts.fieldset {
            fieldset.columns = Some(columns);
        } else if let Some(section) = &mut self.waiting {
            section.columns = Some(columns);
        } else {
            self.columns = Some(columns);
        }
    }

    /// The section waiting, for the item named now, which starts it.
    pub(crate) fn take(&mut self) -> Option<Section> {
        self.waiting.take()
    }

    /// The step, tab and fieldset waiting, for the item named now, which starts them; `None`
    /// when none is.
    pub(crate) fn take_parts(&mut self) -> Option<Parts> {
        let parts = std::mem::take(&mut self.parts);
        let waiting = parts.step.is_some() || parts.tab.is_some() || parts.fieldset.is_some();
        waiting.then_some(parts)
    }
}

//! A section of a form, a page's form or a record's page, and the sections a chain announces.

use super::Columns;

/// A section: its heading, description and columns, and whether it folds. A form's sections
/// don't fold or sit aside; a record's page's may.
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

/// The container's own columns, and the section announced with `.section(..)`, waiting for the
/// field or detail named next. The cursor allows a section's options only right after it, so
/// one is always waiting when they are set.
#[derive(Debug, Default)]
pub(crate) struct Sections {
    /// The container's columns, when it sets them; the panel's otherwise.
    pub columns: Option<Columns>,
    waiting: Option<Section>,
}

impl Sections {
    /// Starts a section at the item named next.
    pub(crate) fn start(&mut self, heading: String) {
        self.waiting = Some(Section {
            heading,
            ..Section::default()
        });
    }

    /// The section waiting for its first item, for its options.
    pub(crate) fn waiting(&mut self) -> Option<&mut Section> {
        self.waiting.as_mut()
    }

    /// The line under the heading of the section just started.
    pub(crate) fn describe(&mut self, text: String) {
        if let Some(section) = &mut self.waiting {
            section.description = Some(text);
        }
    }

    /// The columns of the section just started, or the container's before its first item.
    pub(crate) fn columns(&mut self, columns: Columns) {
        match &mut self.waiting {
            Some(section) => section.columns = Some(columns),
            None => self.columns = Some(columns),
        }
    }

    /// The section waiting, for the item named now, which starts it.
    pub(crate) fn take(&mut self) -> Option<Section> {
        self.waiting.take()
    }
}

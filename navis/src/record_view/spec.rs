//! What a record's page holds, as the panel keeps it: its values, sections and settings, and
//! what the values worked out from the record show besides themselves.

use laravel::model::Model;

use super::{DetailOf, Empty, LabelPosition, ViewStyle};
use crate::allowed::Rules;
use crate::form::{Columns, Parts, Place, Section, Sections};
use crate::icon::Icon;
use crate::kind::{ImageKind, Shows};
use crate::relation::RelationSpec;
use crate::table::{Color, RowText, TableSpec};

/// What a record page's definition holds. Every option's work is done here, once per model;
/// [`RecordView`](super::RecordView) only adds the cursor, so its methods stay one line each.
pub(crate) struct RecordViewSpec<M: Model> {
    entries: Vec<EntrySpec>,
    /// The entry being described: the last one named.
    current: Option<usize>,
    /// The page's columns, and a section announced, waiting for its first entry.
    pub(super) sections: Sections,
    /// Where the page opens, when the resource says; the panel's otherwise.
    pub(super) place: Option<Place>,
    /// How the window it opens in looks, when the resource says.
    pub(super) window: Option<crate::Window>,
    /// Where the labels of the page's values sit, unless a value says.
    pub(super) labels: LabelPosition,
    /// What the page does with empty values, when the resource says; the panel's otherwise.
    empty: Option<Empty>,
    /// How the page shows its values, when the resource says; the panel's otherwise.
    pub(super) style: Option<ViewStyle>,
    /// How the values worked out from the record look, by the value's name.
    looks: Vec<(&'static str, Look<M>)>,
    relations: Vec<RelationSpec>,
}

/// What a value worked out from the record shows besides itself: the table's column of it is
/// given these for the page.
pub(super) struct Look<M> {
    pub tooltip: Option<RowText<M>>,
    pub url: Option<RowText<M>>,
    pub new_tab: bool,
    pub copyable: bool,
    pub icon: Option<Icon>,
    /// The kind the value shows as, and whether its time to the second.
    pub kind: Option<Shows>,
    pub seconds: bool,
}

impl<M> Look<M> {
    /// Changes the picture the value shows as, right after `.image()`.
    pub(super) fn change_image(&mut self, change: impl FnOnce(ImageKind) -> ImageKind) {
        if let Some(kind) = &mut self.kind {
            kind.change_image(change);
        }
    }
}

impl<M> Default for Look<M> {
    fn default() -> Self {
        Self {
            tooltip: None,
            url: None,
            new_tab: false,
            copyable: false,
            icon: None,
            kind: None,
            seconds: false,
        }
    }
}

/// One value on the page, as the resource or its form names it.
#[derive(Clone, Debug)]
pub(crate) struct EntrySpec {
    /// A column of the model, the key of a belongs-to, or a many-to-many's name.
    pub name: &'static str,
    pub label: Option<String>,
    pub span: Option<Columns>,
    /// Takes its section's whole width.
    pub wide: bool,
    /// A section that starts with this entry.
    pub section: Option<Section>,
    /// The tab and the fieldset that start with this entry.
    pub parts: Parts,
    pub label_position: Option<LabelPosition>,
    /// What an empty value shows; a dash by default.
    pub placeholder: Option<String>,
    /// Whether an empty value shows, when this value says.
    pub empty: Option<Empty>,
    /// A short note beside the label, and a line under the value.
    pub hint: Option<String>,
    pub helper: Option<String>,
    /// Text before and after the value.
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub color: Option<Color>,
    /// The page names the value's kind, so it shows as a table's cell, not as its form field.
    pub as_cell: bool,
    /// Who gets the value; for anyone else the page doesn't have it.
    pub rules: Rules,
    /// Laid out as the form is: it is the form's field, for whoever gets that.
    pub of_field: bool,
}

impl EntrySpec {
    /// A value of this name, as the form or the table has it.
    pub(crate) fn named(name: &'static str, label: Option<String>) -> Self {
        Self {
            name,
            label,
            span: None,
            wide: false,
            section: None,
            parts: Parts::default(),
            label_position: None,
            placeholder: None,
            empty: None,
            hint: None,
            helper: None,
            prefix: None,
            suffix: None,
            color: None,
            as_cell: false,
            rules: Rules::default(),
            of_field: false,
        }
    }
}

impl<M: Model> RecordViewSpec<M> {
    pub(crate) fn generated(relations: Vec<RelationSpec>) -> Self {
        Self {
            entries: Vec::new(),
            current: None,
            sections: Sections::default(),
            place: None,
            window: None,
            labels: LabelPosition::Above,
            empty: None,
            style: None,
            looks: Vec::new(),
            relations,
        }
    }

    /// Names the value `value` names; it takes a section announced before it.
    ///
    /// # Panics
    ///
    /// When the relation isn't listed, or is neither a belongs-to nor a many-to-many in
    /// `sync(..)`: a relation's method returns a query whatever its kind, and the list of
    /// relations is the resource's, read at start. Also when the page names the value twice.
    #[track_caller]
    pub(super) fn detail<X: DetailOf<M, K>, K>(mut self, value: X) -> Self {
        let model = M::META.name;
        let (name, label) = value
            .detail(&self.relations)
            .unwrap_or_else(|problem| panic!("Navis: the record page of `{model}` {problem}"));
        assert!(
            self.entries.iter().all(|entry| entry.name != name),
            "Navis: the record page of `{model}` names `{name}` twice"
        );
        self.entries.push(EntrySpec {
            section: self.sections.take(),
            parts: self.sections.take_parts().unwrap_or_default(),
            ..EntrySpec::named(name, label)
        });
        self.current = Some(self.entries.len() - 1);
        self
    }

    /// The value being described: the last one named. The cursor keeps every value's option
    /// after a value, so one is always named here.
    pub(super) fn last(&mut self) -> &mut EntrySpec {
        let model = M::META.name;
        let at = self
            .current
            .unwrap_or_else(|| panic!("Navis: the record page of `{model}` sets a value's option before naming one"));
        &mut self.entries[at]
    }

    /// Where the labels sit: the page's before its first value, else the value's. The cursor
    /// allows it only there.
    pub(super) fn label_position(&mut self, position: LabelPosition) {
        if self.current.is_none() {
            self.labels = position;
            return;
        }
        self.last().label_position = Some(position);
    }

    /// What empty values do: the page's before its first value, else the value's. The cursor
    /// allows it only there.
    pub(super) fn empty(&mut self, empty: Empty) {
        if self.current.is_none() {
            self.empty = Some(empty);
            return;
        }
        self.last().empty = Some(empty);
    }

    /// Lets the user fold the section just started, folded from the start when `collapsed`.
    pub(super) fn fold(&mut self, collapsed: bool) {
        if let Some(section) = self.sections.waiting() {
            section.collapsible = true;
            section.collapsed |= collapsed;
        }
    }

    /// Puts the heading of the section just started beside its values.
    pub(super) fn set_aside(&mut self) {
        if let Some(section) = self.sections.waiting() {
            section.aside = true;
        }
    }

    /// The look of the value named last.
    pub(super) fn look(&mut self) -> &mut Look<M> {
        let name = self.last().name;
        let at = match self.looks.iter().position(|(named, _)| *named == name) {
            Some(at) => at,
            None => {
                self.looks.push((name, Look::default()));
                self.looks.len() - 1
            }
        };
        &mut self.looks[at].1
    }

    /// Where the page opens, when the resource says.
    pub(crate) const fn place(&self) -> Option<Place> {
        self.place
    }

    /// How the window it opens in looks, when the resource says.
    pub(crate) const fn window_asked(&self) -> Option<&crate::Window> {
        self.window.as_ref()
    }

    /// The values the resource names, and the page's columns; none when it names none.
    pub(crate) fn named(&self) -> Option<(Option<Columns>, Vec<EntrySpec>)> {
        (!self.entries.is_empty()).then(|| (self.sections.columns, self.entries.clone()))
    }

    /// What the page does with empty values, when the resource says.
    pub(crate) const fn empty_asked(&self) -> Option<Empty> {
        self.empty
    }

    /// How the page shows its values, when the resource says.
    pub(crate) const fn style_asked(&self) -> Option<ViewStyle> {
        self.style
    }

    /// Where the labels sit, unless a value says.
    pub(crate) const fn label_default(&self) -> LabelPosition {
        self.labels
    }

    /// The page's table, its columns given what the page's values show besides themselves.
    pub(crate) fn dress(&self, mut table: TableSpec<M>) -> TableSpec<M> {
        for (name, look) in &self.looks {
            let Some(column) = table.record_column_mut(name) else {
                continue;
            };
            if look.tooltip.is_some() {
                column.tooltip.clone_from(&look.tooltip);
            }
            if look.url.is_some() {
                column.url.clone_from(&look.url);
            }
            column.new_tab |= look.new_tab;
            column.copyable |= look.copyable;
            if look.icon.is_some() {
                column.icon = look.icon;
            }
            if look.kind.is_some() {
                column.kind.clone_from(&look.kind);
            }
            column.seconds |= look.seconds;
        }
        table
    }
}

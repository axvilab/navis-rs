//! A record's own page: its values, read only, laid out like its form, with the cards and
//! related lists of its edit page under them.
//!
//! ```ignore
//! fn view(view: RecordView<Order>) -> RecordView<Order> {
//!     view.open_in(Place::Drawer)
//!         .section("Order")
//!         .entry(Order::number)
//!         .entry(Order::customer)
//!         .entry(Order::total_cents).label("Total")
//! }
//! ```
//!
//! Without `fn view` the page shows the form's fields in the form's sections and columns, or,
//! for a resource without a form, the table's columns. A value looks as the table shows it
//! (money, dates, badges, booleans, related records as links), and a field the table has no
//! column of as its kind asks: Markdown as formatted text, lists as chips, files as pictures.

use std::marker::PhantomData;

use laravel::model::Model;
use serde::Serialize;

use crate::form::{Columns, FieldOf, FieldView, Place};
use crate::relation::RelationSpec;
use crate::table::cell::Cell;

/// The layout of a resource's record page. See the [module](self) for how it is written.
pub struct RecordView<M: Model> {
    entries: Vec<EntrySpec>,
    /// The entry being described: the last one named.
    current: Option<usize>,
    /// A section announced with [`section`](Self::section), waiting for its first entry.
    pending_section: Option<Section>,
    /// The page's columns, when it sets them.
    columns: Option<Columns>,
    /// Where the page opens, when the resource says; the panel's otherwise.
    place: Option<Place>,
    relations: Vec<RelationSpec>,
    model: PhantomData<fn() -> M>,
}

/// A section's heading, description and columns.
pub(crate) type Section = (String, Option<String>, Option<Columns>);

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
}

impl<M: Model> RecordView<M> {
    pub(crate) fn generated(relations: Vec<RelationSpec>) -> Self {
        Self {
            entries: Vec::new(),
            current: None,
            pending_section: None,
            columns: None,
            place: None,
            relations,
            model: PhantomData,
        }
    }

    /// Where the page opens: a page of its own (the default), or a dialog or drawer over the
    /// table, which stays where it was. [`Panel::view_in`](crate::Panel::view_in) sets it for
    /// every resource.
    #[must_use]
    pub const fn open_in(mut self, place: Place) -> Self {
        self.place = Some(place);
        self
    }

    /// Names the value shown next: a column of the model, `.entry(Order::number)`, or a relation
    /// the resource lists, a belongs-to, `.entry(Order::customer)`, or a many-to-many in
    /// `sync(..)`. Naming any replaces the values the page takes from the form. The methods that
    /// follow change this value.
    ///
    /// # Panics
    ///
    /// When the relation isn't listed, or is neither a belongs-to nor a many-to-many in
    /// `sync(..)`.
    #[must_use]
    #[track_caller]
    pub fn entry<C: FieldOf<M, K>, K>(mut self, column: C) -> Self {
        let (name, label) = match column.field(Some(&self.relations)) {
            Ok(found) => found,
            Err(problem) => panic!("Navis: the record page of `{}` {problem}", M::META.name),
        };
        assert!(
            self.entries.iter().all(|entry| entry.name != name),
            "Navis: the record page of `{}` names `{name}` twice",
            M::META.name
        );
        self.entries.push(EntrySpec {
            name,
            label,
            span: None,
            wide: false,
            section: self.pending_section.take(),
        });
        self.current = Some(self.entries.len() - 1);
        self
    }

    /// The value's label. Without it the label is the form's, or the column's name in words.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.last().label = Some(label.into());
        self
    }

    /// How many of its section's columns the value takes; one by default.
    #[must_use]
    pub fn span(mut self, columns: Columns) -> Self {
        self.last().span = Some(columns);
        self
    }

    /// The value takes its section's whole width, however many columns there are.
    #[must_use]
    pub fn wide(mut self) -> Self {
        self.last().wide = true;
        self
    }

    /// Starts a section at the value named next; it runs to the next section or the page's end.
    #[must_use]
    pub fn section(mut self, heading: impl Into<String>) -> Self {
        self.pending_section = Some((heading.into(), None, None));
        self
    }

    /// A line under the heading of the section just started.
    ///
    /// # Panics
    ///
    /// When no section was just started.
    #[must_use]
    pub fn section_description(mut self, text: impl Into<String>) -> Self {
        let Some(section) = &mut self.pending_section else {
            panic!(
                "Navis: the record page of `{}` describes a section before starting one",
                M::META.name
            );
        };
        section.1 = Some(text.into());
        self
    }

    /// How many columns the values are laid out in: the page's, when given before any value
    /// or section is named, or the section's, right after [`section`](Self::section). The
    /// panel's [`form_columns`](crate::Panel::form_columns) otherwise.
    ///
    /// # Panics
    ///
    /// When a value was named since the last section started.
    #[must_use]
    pub fn columns(mut self, columns: Columns) -> Self {
        if let Some(section) = &mut self.pending_section {
            section.2 = Some(columns);
            return self;
        }
        assert!(
            self.current.is_none(),
            "Navis: the record page of `{}` sets columns after naming a value; give the page's before its first value, or a section's right after `.section(..)`",
            M::META.name
        );
        self.columns = Some(columns);
        self
    }

    fn last(&mut self) -> &mut EntrySpec {
        let model = M::META.name;
        let at = self
            .current
            .unwrap_or_else(|| panic!("Navis: the record page of `{model}` sets a value's option before naming one"));
        &mut self.entries[at]
    }

    /// Where the page opens, when the resource says.
    pub(crate) const fn place(&self) -> Option<Place> {
        self.place
    }

    /// The values the resource names, and the page's columns; none when it names none.
    pub(crate) fn named(&self) -> Option<(Option<Columns>, Vec<EntrySpec>)> {
        (!self.entries.is_empty()).then(|| (self.columns, self.entries.clone()))
    }
}

/// One value on the page, as its template draws it.
#[derive(Debug, Serialize)]
pub(crate) struct EntryView {
    pub name: String,
    pub label: String,
    /// `full` for its section's whole width, else how many of its columns it takes.
    pub span: &'static str,
    /// `cell`: as the table shows it; else the form field's kind: `markdown`, `textarea`,
    /// `tags`, `choices`, `rows`, `pairs`, `file` or `files`.
    pub kind: &'static str,
    pub cell: Option<Cell>,
    pub field: Option<FieldView>,
    /// Markdown as safe HTML.
    pub html: Option<String>,
    /// Nothing to show: the template says so.
    pub empty: bool,
}

/// A run of values under one heading; the values before the first section have none.
#[derive(Debug, Serialize)]
pub(crate) struct EntrySection {
    pub heading: Option<String>,
    pub description: Option<String>,
    pub columns: Option<u8>,
    pub entries: Vec<EntryView>,
}

/// The form fields a record's page draws as their kind asks rather than as a table's cell.
pub(crate) const FIELD_KINDS: [&str; 8] = [
    "markdown", "textarea", "tags", "choices", "rows", "pairs", "file", "files",
];

/// An entry of the form field `field`: empty when it holds nothing.
pub(crate) fn field_entry(name: &'static str, label: String, span: &'static str, field: FieldView) -> EntryView {
    let empty = match field.control {
        "tags" | "choices" | "rows" => field.items.as_array().is_none_or(Vec::is_empty),
        "pairs" => field.items.as_object().is_none_or(serde_json::Map::is_empty),
        "file" => field.file.is_none(),
        "files" => field.files.is_empty(),
        _ => field.value.trim().is_empty(),
    };
    let html = (field.control == "markdown" && !empty).then(|| crate::markdown::to_html(&field.value));
    EntryView {
        name: name.to_owned(),
        label,
        span,
        kind: field.control,
        cell: None,
        field: Some(field),
        html,
        empty,
    }
}

/// An entry of a value as the table shows it.
pub(crate) fn cell_entry(label: String, span: &'static str, cell: Cell) -> EntryView {
    EntryView {
        name: cell.name.clone(),
        label,
        span,
        kind: "cell",
        empty: cell.placeholder && cell.text.is_empty(),
        cell: Some(cell),
        field: None,
        html: None,
    }
}

/// The span a template reads: `full`, or `1` to `4`.
pub(crate) const fn span_of(span: Option<Columns>, wide: bool) -> &'static str {
    if wide {
        return "full";
    }
    match span {
        Some(Columns::Two) => "2",
        Some(Columns::Three) => "3",
        Some(Columns::Four) => "4",
        _ => "1",
    }
}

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

use crate::form::{Columns, FieldOf, FieldView, Place, ResourceInputs};
use crate::i18n::Names;
use crate::icon::Icon;
use crate::relation::RelationSpec;
use crate::table::cell::Cell;
use crate::table::{Color, RowText, TableSpec, row_text};

/// Where a value's label sits on a record's page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum LabelPosition {
    /// Above the value.
    #[default]
    Above,
    /// Beside the value, on its line.
    Inline,
    /// Not shown; screen readers still read it.
    Hidden,
}

impl LabelPosition {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Above => "above",
            Self::Inline => "inline",
            Self::Hidden => "hidden",
        }
    }
}

/// What a record's page does with a value the record doesn't hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Empty {
    /// Shows it with its placeholder, a dash unless [`RecordView::placeholder`] says.
    #[default]
    Placeholder,
    /// Leaves it out, and a section whose values are all empty too.
    Hide,
}

/// How a record's own page shows its values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ViewStyle {
    /// Each value as the table shows it, a name and its value, laid out like the form.
    #[default]
    Details,
    /// The record's edit form with every control disabled and nothing to save.
    DisabledForm,
    /// The old name of [`ViewStyle::Details`].
    #[deprecated(since = "0.3.0", note = "use `ViewStyle::Details`")]
    Entries,
}

/// The layout of a resource's record page; `docs/record-pages.md` in the repository is the guide.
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
    /// Where the labels of the page's values sit, unless a value says.
    labels: LabelPosition,
    /// What the page does with empty values, when the resource says; the panel's otherwise.
    empty: Option<Empty>,
    /// How the page shows its values, when the resource says; the panel's otherwise.
    style: Option<ViewStyle>,
    /// How the values worked out from the record look, by the value's name.
    looks: Vec<(&'static str, Look<M>)>,
    relations: Vec<RelationSpec>,
    model: PhantomData<fn() -> M>,
}

/// What a value worked out from the record shows besides itself: the table's column of it is
/// given these for the page.
struct Look<M> {
    tooltip: Option<RowText<M>>,
    url: Option<RowText<M>>,
    new_tab: bool,
    copyable: bool,
    icon: Option<Icon>,
}

impl<M> Default for Look<M> {
    fn default() -> Self {
        Self {
            tooltip: None,
            url: None,
            new_tab: false,
            copyable: false,
            icon: None,
        }
    }
}

/// A section of the page: its heading, description and columns, and whether it folds.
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
            label_position: None,
            placeholder: None,
            empty: None,
            hint: None,
            helper: None,
            prefix: None,
            suffix: None,
            color: None,
        }
    }
}

impl<M: Model> RecordView<M> {
    pub(crate) fn generated(relations: Vec<RelationSpec>) -> Self {
        Self {
            entries: Vec::new(),
            current: None,
            pending_section: None,
            columns: None,
            place: None,
            labels: LabelPosition::Above,
            empty: None,
            style: None,
            looks: Vec::new(),
            relations,
            model: PhantomData,
        }
    }

    /// Where the page opens: a page of its own, or a dialog or drawer over the table, which
    /// stays where it was. Unsaid, a resource whose form edits in a dialog and that has no cards
    /// or related lists opens it in the same kind of dialog; else
    /// [`Panel::view_in`](crate::Panel::view_in) decides, a page of its own by default.
    #[must_use]
    pub const fn open_in(mut self, place: Place) -> Self {
        self.place = Some(place);
        self
    }

    /// How the page shows its values: [`ViewStyle::Details`], or the edit form disabled with
    /// [`ViewStyle::DisabledForm`] (for a resource with a form). The panel's
    /// [`view_style`](crate::Panel::view_style) otherwise.
    #[must_use]
    pub const fn style(mut self, style: ViewStyle) -> Self {
        self.style = Some(style);
        self
    }

    /// Names the value shown next: a column of the model, `.detail(Order::number)`, or a relation
    /// the resource lists, a belongs-to, `.detail(Order::customer)`, or a many-to-many in
    /// `sync(..)`. Naming any replaces the values the page takes from the form. The methods that
    /// follow change this value.
    ///
    /// # Panics
    ///
    /// When the relation isn't listed, or is neither a belongs-to nor a many-to-many in
    /// `sync(..)`.
    #[must_use]
    #[track_caller]
    pub fn detail<C: FieldOf<M, ResourceInputs, K>, K>(mut self, column: C) -> Self {
        let (name, label) = match column.field(&self.relations, &[]) {
            Ok(found) => found,
            Err(problem) => panic!("Navis: the record page of `{}` {problem}", M::META.name),
        };
        assert!(
            self.entries.iter().all(|entry| entry.name != name),
            "Navis: the record page of `{}` names `{name}` twice",
            M::META.name
        );
        self.entries.push(EntrySpec {
            section: self.pending_section.take(),
            ..EntrySpec::named(name, label)
        });
        self.current = Some(self.entries.len() - 1);
        self
    }

    /// The old name of [`RecordView::detail`].
    #[deprecated(since = "0.3.0", note = "use `.detail(..)`")]
    #[must_use]
    #[track_caller]
    pub fn entry<C: FieldOf<M, ResourceInputs, K>, K>(self, column: C) -> Self {
        self.detail(column)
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
        self.pending_section = Some(Section {
            heading: heading.into(),
            ..Section::default()
        });
        self
    }

    /// A line under the heading of the section just started.
    ///
    /// # Panics
    ///
    /// When no section was just started.
    #[must_use]
    pub fn section_description(mut self, text: impl Into<String>) -> Self {
        self.started("describes").description = Some(text.into());
        self
    }

    /// Lets the user fold the section just started by its heading; it starts open.
    ///
    /// # Panics
    ///
    /// When no section was just started.
    #[must_use]
    pub fn collapsible(mut self) -> Self {
        self.started("folds").collapsible = true;
        self
    }

    /// Like [`collapsible`](Self::collapsible), and the section starts folded.
    ///
    /// # Panics
    ///
    /// When no section was just started.
    #[must_use]
    pub fn collapsed(mut self) -> Self {
        let section = self.started("folds");
        section.collapsible = true;
        section.collapsed = true;
        self
    }

    /// Puts the heading and description of the section just started beside its values, on a
    /// wide window, rather than above them.
    ///
    /// # Panics
    ///
    /// When no section was just started.
    #[must_use]
    pub fn aside(mut self) -> Self {
        self.started("sets aside").aside = true;
        self
    }

    /// Where the labels of the page's values sit: above them by default, beside them, or
    /// hidden. A value's own [`label_position`](Self::label_position) wins.
    #[must_use]
    pub const fn labels(mut self, position: LabelPosition) -> Self {
        self.labels = position;
        self
    }

    /// Where the value's label sits.
    #[must_use]
    pub fn label_position(mut self, position: LabelPosition) -> Self {
        self.last().label_position = Some(position);
        self
    }

    /// What the value shows when it is empty, translated as the panel's other texts are. A
    /// dash by default.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.last().placeholder = Some(text.into());
        self
    }

    /// What an empty value does: [`Empty::Placeholder`] shows its placeholder, [`Empty::Hide`]
    /// leaves it out (and a section whose values are all empty). Before the first value is
    /// named it is the page's; after one, that value's. A value given its own
    /// [`placeholder`](Self::placeholder) shows it. The panel's
    /// [`view_empty`](crate::Panel::view_empty) otherwise, which shows them by default.
    ///
    /// ```ignore
    /// view.empty(Empty::Hide)
    ///     .entry(Product::name)
    ///     .entry(Product::description).empty(Empty::Placeholder)
    /// ```
    #[must_use]
    pub fn empty(mut self, empty: Empty) -> Self {
        if self.current.is_none() {
            self.empty = Some(empty);
            return self;
        }
        self.last().empty = Some(empty);
        self
    }

    /// A short note at the end of the value's label line, such as "Read only".
    #[must_use]
    pub fn hint(mut self, text: impl Into<String>) -> Self {
        self.last().hint = Some(text.into());
        self
    }

    /// A line of help under the value.
    #[must_use]
    pub fn helper(mut self, text: impl Into<String>) -> Self {
        self.last().helper = Some(text.into());
        self
    }

    /// Text before the value, such as "No.".
    #[must_use]
    pub fn prefix(mut self, text: impl Into<String>) -> Self {
        self.last().prefix = Some(text.into());
        self
    }

    /// Text after the value, such as "kg".
    #[must_use]
    pub fn suffix(mut self, text: impl Into<String>) -> Self {
        self.last().suffix = Some(text.into());
        self
    }

    /// The value's text in a colour of the panel's palette.
    #[must_use]
    pub fn color(mut self, color: Color) -> Self {
        self.last().color = Some(color);
        self
    }

    /// Text shown when the pointer rests on the value, worked out from the record; `None`, or
    /// an empty text, shows none.
    #[must_use]
    pub fn tooltip<R: Into<Option<String>>>(mut self, text: impl Fn(&M) -> R + Send + Sync + 'static) -> Self {
        self.look().tooltip = Some(row_text(text));
        self
    }

    /// Makes the value a link to the address worked out from the record; `None`, or an empty
    /// text, leaves the value without one.
    #[must_use]
    pub fn link<R: Into<Option<String>>>(mut self, address: impl Fn(&M) -> R + Send + Sync + 'static) -> Self {
        self.look().url = Some(row_text(address));
        self
    }

    /// Makes the value a link to the address worked out from the record.
    #[deprecated(since = "0.4.0", note = "use `.link(..)`")]
    #[must_use]
    pub fn url(self, address: impl Fn(&M) -> String + Send + Sync + 'static) -> Self {
        self.link(address)
    }

    /// Opens the value's [link](Self::link) in a new tab.
    #[must_use]
    pub fn new_tab(mut self) -> Self {
        self.look().new_tab = true;
        self
    }

    /// Opens the value's [link](Self::link) in a new tab.
    #[deprecated(since = "0.4.0", note = "use `.new_tab()`")]
    #[must_use]
    pub fn open_in_new_tab(self) -> Self {
        self.new_tab()
    }

    /// Adds a button that copies the value.
    #[must_use]
    pub fn copyable(mut self) -> Self {
        self.look().copyable = true;
        self
    }

    /// An icon before the value.
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self {
        self.look().icon = Some(icon);
        self
    }

    /// The section just started, for its options.
    fn started(&mut self, doing: &str) -> &mut Section {
        let model = M::META.name;
        let Some(section) = &mut self.pending_section else {
            panic!("Navis: the record page of `{model}` {doing} a section before starting one");
        };
        section
    }

    /// The look of the value named last.
    fn look(&mut self) -> &mut Look<M> {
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
            section.columns = Some(columns);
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
        }
        table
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
    /// `above`, `inline` or `hidden`.
    pub label_position: &'static str,
    /// What an empty value shows, when not a dash.
    pub placeholder: Option<String>,
    pub hint: Option<String>,
    pub helper: Option<String>,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub color: Option<&'static str>,
}

impl EntryView {
    /// The entry with what `spec` adds to its value, its texts in the reader's language;
    /// `labels` is where the page puts labels.
    pub(crate) fn dressed(mut self, spec: &EntrySpec, labels: LabelPosition, names: &Names<'_>) -> Self {
        let text = |text: &Option<String>| text.as_deref().map(|text| names.text(text));
        self.label_position = spec.label_position.unwrap_or(labels).as_str();
        self.placeholder = text(&spec.placeholder);
        self.hint = text(&spec.hint);
        self.helper = text(&spec.helper);
        self.prefix = text(&spec.prefix);
        self.suffix = text(&spec.suffix);
        self.color = spec.color.map(Color::as_str);
        if let (Some(cell), Some(placeholder)) = (&mut self.cell, &self.placeholder)
            && cell.placeholder
        {
            cell.text.clone_from(placeholder);
        }
        self
    }
}

/// A run of values under one heading; the values before the first section have none.
#[derive(Debug, Serialize)]
pub(crate) struct EntrySection {
    pub heading: Option<String>,
    pub description: Option<String>,
    pub columns: Option<u8>,
    pub collapsible: bool,
    pub collapsed: bool,
    pub aside: bool,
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
        label_position: LabelPosition::Above.as_str(),
        placeholder: None,
        hint: None,
        helper: None,
        prefix: None,
        suffix: None,
        color: None,
    }
}

/// An entry of a value as the table shows it.
pub(crate) fn cell_entry(label: String, span: &'static str, cell: Cell) -> EntryView {
    EntryView {
        name: cell.name.clone(),
        label,
        span,
        kind: "cell",
        empty: cell.empty,
        cell: Some(cell),
        field: None,
        html: None,
        label_position: LabelPosition::Above.as_str(),
        placeholder: None,
        hint: None,
        helper: None,
        prefix: None,
        suffix: None,
        color: None,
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

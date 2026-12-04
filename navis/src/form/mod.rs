//! Forms: creating and editing a record.
//!
//! A resource gets a form by naming the struct that fills its model:
//! `#[navis::resource(input = StoreProduct)]`, where `StoreProduct` is the application's own
//! `#[laravel::input(fills = Product)]`. The form has a field for each field of the struct, the
//! struct's validation decides what may be saved, and the model is written through the struct,
//! so nothing the struct doesn't name can be set.
//!
//! The form arrives generated from the struct. A resource changes it in `fn form`, naming a
//! field by the model's column of the same name; the methods that follow change that field:
//!
//! ```ignore
//! fn form(form: Form<Product>) -> Form<Product> {
//!     form.field(Product::price_cents).label("Price").helper("In cents.")
//!         .section("Description")
//!         .field(Product::description).textarea().wide()
//! }
//! ```

#[doc(hidden)]
pub mod probe;
pub mod upload;

use std::marker::PhantomData;

use laravel::model::{Column, Model};
use laravel::time::tz::TimeZone;
use serde::Serialize;

use self::probe::{Field, FieldKind};
use crate::i18n::Names;
use crate::resource::words;
use crate::table::cell::{self, Scalar};
use crate::table::list::Choice;

/// Where a form opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// A page of its own.
    #[default]
    Page,
    /// A window over the table, which stays where it was.
    Modal,
    /// A panel that slides in from the side, the full height of the window.
    Drawer,
}

impl Place {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Modal => "modal",
            Self::Drawer => "drawer",
        }
    }
}

/// How one field of a form is shown.
struct FieldSpec {
    field: Field,
    label: Option<String>,
    helper: Option<String>,
    placeholder: Option<String>,
    /// Edited in a box of this many lines instead of one line.
    rows: Option<u8>,
    /// Takes the form's whole width.
    wide: bool,
    /// A section that starts with this field: its heading and description.
    section: Option<(String, Option<String>)>,
    /// For a file field: the disk and directory its files go to (the resource's address by
    /// default), and the kinds of file the browser offers.
    disk: String,
    directory: Option<String>,
    accept: Option<String>,
}

/// The definition of a resource's form. See the [module](self) for how it is written.
pub struct Form<M: Model> {
    fields: Vec<FieldSpec>,
    /// The field being described: the last one named.
    current: Option<usize>,
    /// A section announced with [`section`](Self::section), waiting for its first field.
    pending_section: Option<(String, Option<String>)>,
    create_in: Place,
    edit_in: Place,
    model: PhantomData<fn() -> M>,
}

impl<M: Model> Form<M> {
    /// The form generated from the input struct's fields.
    pub(crate) fn generated(fields: Vec<Field>) -> Self {
        let fields = fields
            .into_iter()
            .map(|field| FieldSpec {
                field,
                label: None,
                helper: None,
                placeholder: None,
                rows: None,
                wide: false,
                section: None,
                disk: "public".into(),
                directory: None,
                accept: None,
            })
            .collect();
        Self {
            fields,
            current: None,
            pending_section: None,
            create_in: Place::Page,
            edit_in: Place::Page,
            model: PhantomData,
        }
    }

    /// Where the form for a new record opens. A page by default.
    #[must_use]
    pub fn create_in(mut self, place: Place) -> Self {
        self.create_in = place;
        self
    }

    /// Where the form for an existing record opens. A page by default.
    #[must_use]
    pub fn edit_in(mut self, place: Place) -> Self {
        self.edit_in = place;
        self
    }

    /// Where both forms open.
    #[must_use]
    pub fn open_in(self, place: Place) -> Self {
        self.create_in(place).edit_in(place)
    }

    /// Where the form opens: for an existing record when `editing`.
    pub(crate) const fn place(&self, editing: bool) -> Place {
        if editing { self.edit_in } else { self.create_in }
    }

    /// Names the field that fills this column. The methods that follow change this field.
    ///
    /// # Panics
    ///
    /// When the input struct has no field of that name.
    #[must_use]
    pub fn field<T>(self, column: Column<M, T>) -> Self {
        self.field_named(column.name())
    }

    /// Names a field of the input struct that isn't a column of the model.
    ///
    /// # Panics
    ///
    /// When the input struct has no field of that name.
    #[must_use]
    pub fn field_named(mut self, name: &str) -> Self {
        let at = self.fields.iter().position(|spec| spec.field.name == name);
        let Some(at) = at else {
            panic!(
                "Navis: the form of `{}` names the field `{name}`, which its input struct doesn't have",
                M::META.name
            );
        };
        if let Some(section) = self.pending_section.take() {
            self.fields[at].section = Some(section);
        }
        self.current = Some(at);
        self
    }

    fn last(&mut self) -> &mut FieldSpec {
        let model = M::META.name;
        let at = self
            .current
            .unwrap_or_else(|| panic!("Navis: the form of `{model}` sets a field option before naming a field"));
        &mut self.fields[at]
    }

    /// The field's label. Without it the label is the field's name in words.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.last().label = Some(label.into());
        self
    }

    /// A line of help under the field: text, or the id of a message in the application's
    /// translations, as are a section's heading and description and a field's placeholder.
    #[must_use]
    pub fn helper(mut self, text: impl Into<String>) -> Self {
        self.last().helper = Some(text.into());
        self
    }

    /// What the empty field shows.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.last().placeholder = Some(text.into());
        self
    }

    /// Edits the text in a box of several lines that grows with it.
    #[must_use]
    pub fn textarea(mut self) -> Self {
        self.last().rows = Some(4);
        self
    }

    /// Gives the field the form's whole width.
    #[must_use]
    pub fn wide(mut self) -> Self {
        self.last().wide = true;
        self
    }

    fn file_field(&mut self, option: &str) -> &mut FieldSpec {
        let model = M::META.name;
        let spec = self.last();
        assert!(
            spec.field.kind == FieldKind::File,
            "Navis: the form of `{model}` sets `{option}` on `{}`, which isn't a file field",
            spec.field.name
        );
        spec
    }

    /// The disk a file field keeps its files on. `public` by default, whose files the
    /// application serves at `/storage`.
    ///
    /// # Panics
    ///
    /// When the field isn't a file field.
    #[must_use]
    pub fn disk(mut self, disk: impl Into<String>) -> Self {
        self.file_field("disk").disk = disk.into();
        self
    }

    /// The directory on the disk a file field keeps its files in. The resource's address, such
    /// as `products`, by default.
    ///
    /// # Panics
    ///
    /// When the field isn't a file field.
    #[must_use]
    pub fn directory(mut self, directory: impl Into<String>) -> Self {
        self.file_field("directory").directory = Some(directory.into());
        self
    }

    /// The kinds of file the browser offers to choose, such as `image/*` or `.pdf,.docx`. It only
    /// helps the user pick: the input struct's rules decide what is accepted.
    ///
    /// # Panics
    ///
    /// When the field isn't a file field.
    #[must_use]
    pub fn accept(mut self, kinds: impl Into<String>) -> Self {
        self.file_field("accept").accept = Some(kinds.into());
        self
    }

    /// Where each file field keeps its files; `slug` is the default directory.
    pub(crate) fn shelves(&self, slug: &str) -> Vec<upload::Shelf> {
        self.fields
            .iter()
            .filter(|spec| spec.field.kind == FieldKind::File)
            .map(|spec| upload::Shelf {
                field: spec.field.name,
                disk: spec.disk.clone(),
                directory: spec.directory.clone().unwrap_or_else(|| slug.to_owned()),
            })
            .collect()
    }

    /// The input struct's file fields.
    pub(crate) fn files(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.fields
            .iter()
            .filter(|spec| spec.field.kind == FieldKind::File)
            .map(|spec| spec.field.name)
    }

    /// Starts a section at the field named next; it runs to the next section or the form's end.
    #[must_use]
    pub fn section(mut self, heading: impl Into<String>) -> Self {
        self.pending_section = Some((heading.into(), None));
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
                "Navis: the form of `{}` describes a section before starting one",
                M::META.name
            );
        };
        section.1 = Some(text.into());
        self
    }

    /// Stops the application when the definition can't be shown as written.
    pub(crate) fn checked(self) -> Self {
        assert!(
            self.pending_section.is_none(),
            "Navis: the form of `{}` starts a section and names no field after it",
            M::META.name
        );
        self
    }

    /// The fields that hold a moment in time.
    pub(crate) fn moments(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| spec.field.kind == FieldKind::Moment)
            .map(|spec| spec.field.name)
            .collect()
    }

    /// The names of the input struct's fields.
    pub(crate) fn names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.fields.iter().map(|spec| spec.field.name)
    }
}

/// One field, as the form template draws it.
#[derive(Debug, Serialize)]
pub(crate) struct FieldView {
    pub name: &'static str,
    pub id: String,
    pub label: String,
    /// `text`, `textarea`, `number`, `date`, `password`, `checkbox` or `select`.
    pub control: &'static str,
    /// The record's value; empty for a new record and always for a password.
    pub value: String,
    pub required: bool,
    /// A number's step: `any` for fractions.
    pub step: Option<&'static str>,
    pub options: Vec<Choice>,
    pub helper: Option<String>,
    pub placeholder: Option<String>,
    pub rows: Option<u8>,
    /// `full` for the form's whole width, else `1`.
    pub span: &'static str,
    /// For a file field: the kinds of file offered, and the file stored now.
    pub accept: Option<String>,
    pub file: Option<upload::FileView>,
}

/// A run of fields under one heading; the fields before the first section have none.
#[derive(Debug, Serialize)]
pub(crate) struct SectionView {
    pub heading: Option<String>,
    pub description: Option<String>,
    pub fields: Vec<FieldView>,
}

/// The form for `record`, or for a new record when there is none. Fields the form can't draw
/// yet (lists, nested structs) are left out.
pub(crate) fn view<M: Model>(
    form: &Form<M>,
    record: Option<&M>,
    names: &Names<'_>,
    zone: &TimeZone,
) -> Vec<SectionView> {
    let mut sections = vec![SectionView {
        heading: None,
        description: None,
        fields: Vec::new(),
    }];
    for spec in &form.fields {
        if let Some((heading, description)) = &spec.section {
            let text = |text: &str| names.i18n.text_or(names.lang, text);
            sections.push(SectionView {
                heading: Some(text(heading)),
                description: description.as_deref().map(text),
                fields: Vec::new(),
            });
        }
        if matches!(spec.field.kind, FieldKind::List | FieldKind::Other) {
            continue;
        }
        if let Some(section) = sections.last_mut() {
            section.fields.push(field_view(spec, record, names, zone));
        }
    }
    sections.retain(|section| !section.fields.is_empty());
    sections
}

fn field_view<M: Model>(spec: &FieldSpec, record: Option<&M>, names: &Names<'_>, zone: &TimeZone) -> FieldView {
    let field = &spec.field;
    // The column of the same name says what the model holds there.
    let column = M::META.columns.iter().find(|column| column.name == field.name);
    let read = record
        .zip(column)
        .map(|(record, column)| cell::read((column.value)(record)));
    let control = if spec.rows.is_some() && field.kind == FieldKind::Text {
        "textarea"
    } else {
        control(field)
    };
    let value = match read.and_then(|(_, value)| value) {
        Some(_) if control == "password" => String::new(),
        Some(Scalar::Boolean(flag)) => if flag { "1" } else { "0" }.to_owned(),
        // What the browser's date and time controls take: the panel's clock, to the minute.
        Some(Scalar::Moment(moment)) => zone.to_datetime(moment).strftime(LOCAL).to_string(),
        Some(Scalar::DateTime(moment)) => moment.strftime(LOCAL).to_string(),
        Some(Scalar::Time(time)) => time.strftime("%H:%M").to_string(),
        Some(value) => value.plain(),
        None => String::new(),
    };
    FieldView {
        name: field.name,
        id: format!("nv-field-{}", field.name),
        label: names.field(field.name, spec.label.as_deref()),
        control,
        value,
        required: !field.optional && control != "checkbox",
        step: (field.kind == FieldKind::Number).then_some("any"),
        options: match &field.kind {
            FieldKind::Choice(values) => values
                .iter()
                .map(|value| Choice {
                    value: (*value).to_owned(),
                    label: names.value(field.name, value, || words(value)),
                })
                .collect(),
            _ => Vec::new(),
        },
        helper: spec.helper.as_deref().map(|text| names.i18n.text_or(names.lang, text)),
        placeholder: spec
            .placeholder
            .as_deref()
            .map(|text| names.i18n.text_or(names.lang, text)),
        rows: spec.rows,
        span: if spec.wide { "full" } else { "1" },
        accept: spec.accept.clone(),
        file: None,
    }
}

/// How a date with a time is written in a form: what `<input type="datetime-local">` sends.
pub(crate) const LOCAL: &str = "%Y-%m-%dT%H:%M";

/// The control a field is edited with.
fn control(field: &Field) -> &'static str {
    match &field.kind {
        FieldKind::Boolean => "checkbox",
        FieldKind::Integer | FieldKind::Number => "number",
        FieldKind::Choice(_) => "select",
        FieldKind::File => "file",
        FieldKind::Date => "date",
        FieldKind::Time => "time",
        FieldKind::DateTime | FieldKind::Moment => "datetime-local",
        _ if field.name.ends_with("password") => "password",
        _ => "text",
    }
}

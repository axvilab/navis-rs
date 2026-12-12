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

pub(crate) mod json;
pub(crate) mod probe;
pub(crate) mod upload;

use std::any::Any;
use std::marker::PhantomData;
use std::sync::Arc;

use laravel::db::Builder;
use laravel::model::{Column, IntoHas, Model};
use laravel::time::tz::TimeZone;
use serde::Serialize;

use self::probe::{Field, FieldKind};
use crate::Currency;
use crate::action::{Action, Run, Spec};
use crate::format::Formats;
use crate::i18n::Names;
use crate::icon::Icon;
use crate::relation::{Related, RelationKind, RelationSpec};
use crate::resource::words;
use crate::table::cell::{self, Scalar};
use crate::table::list::Choice;
use crate::table::{ColumnSpec, Marks};

/// Where a form opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Place {
    /// A page of its own.
    #[default]
    Page,
    /// A window over the table, which stays where it was.
    Modal,
    /// A panel that slides in from the side, the full height of the window.
    Drawer,
}

/// Where a form goes once it is saved: set for the panel
/// ([`Panel::after_create`](crate::Panel::after_create),
/// [`Panel::after_update`](crate::Panel::after_update)) or a form ([`Form::after_create`],
/// [`Form::after_update`]), the form's winning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum AfterSave {
    /// Back where the form was opened from: the table, a record's page, a related list.
    #[default]
    Back,
    /// The record's own page; back, as [`AfterSave::Back`], when records have none or the user
    /// may not see this one there.
    View,
    /// The record's edit form; back, as [`AfterSave::Back`], when the user may not change it.
    Edit,
}

/// How many columns a form lays its fields out in, and how many a field spans: set for the
/// panel ([`Panel::form_columns`](crate::Panel::form_columns), two by default), a form
/// ([`Form::columns`]), a section, or a field ([`Form::span`]), the nearest winning. On a narrow
/// window every form is one column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Columns {
    One,
    #[default]
    Two,
    Three,
    Four,
}

impl Columns {
    /// The number of columns.
    pub const fn count(self) -> u8 {
        match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Three => 3,
            Self::Four => 4,
        }
    }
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
pub(crate) struct FieldSpec {
    field: Field,
    /// Blocks the form put just before this field.
    blocks: Vec<crate::block::Block>,
    label: Option<String>,
    helper: Option<String>,
    placeholder: Option<String>,
    /// Edited in a box of this many lines instead of one line.
    rows: Option<u8>,
    /// Takes the form's whole width.
    wide: bool,
    /// Takes this many of its section's columns.
    span: Option<Columns>,
    /// A section that starts with this field: its heading, description and columns.
    section: Option<(String, Option<String>, Option<Columns>)>,
    /// For a file field: the disk and directory its files go to (the resource's address by
    /// default), and the kinds of file the browser offers.
    disk: String,
    directory: Option<String>,
    accept: Vec<FileKind>,
    /// Money in this currency; `minor` when the field takes the currency's smallest unit.
    money: Option<Money>,
    /// Shown only while another field holds one of these values, as the form sends them.
    when: Option<(&'static str, Vec<String>)>,
    /// Edited as markdown, with buttons for its marks and a preview.
    markdown: bool,
    /// A select with search whatever the number of its values.
    searchable: bool,
    /// The icons and colours of its values, borrowed from the table's column of the same name.
    marks: Marks,
    /// For a belongs-to's key: which of the related records it offers.
    options: Option<Narrowing>,
    /// For a belongs-to's key: what each related record it offers is called.
    record_title: Option<Titling>,
    /// For a belongs-to's key: whether a new related record may be created from it, and whether
    /// the picked one may be changed, when the field says; the form's or the panel's otherwise.
    creatable: Option<bool>,
    editable: Option<bool>,
    /// Which of the resource's forms show it, and which show it without sending it, when the
    /// form says.
    per_form: Option<PerForm>,
}

/// What a resource's form says of one field's place in its two forms, the form for a new record
/// and the form for a record: [`Form::disabled`], [`Form::disabled_on_edit`],
/// [`Form::only_on_create`] or [`Form::only_on_edit`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PerForm {
    Disabled,
    DisabledOnEdit,
    OnlyOnCreate,
    OnlyOnEdit,
}

impl PerForm {
    /// The method that says it, as messages at start name it.
    pub(crate) const fn method(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::DisabledOnEdit => "disabled_on_edit",
            Self::OnlyOnCreate => "only_on_create",
            Self::OnlyOnEdit => "only_on_edit",
        }
    }

    /// Whether the form for a record, when `editing`, or for a new record, sends the field.
    pub(crate) const fn sends(self, editing: bool) -> bool {
        match self {
            Self::Disabled => false,
            Self::DisabledOnEdit | Self::OnlyOnCreate => !editing,
            Self::OnlyOnEdit => editing,
        }
    }
}

/// Which of a related model's records a field offers, as [`Form::options`] narrows them: a
/// `Narrow<N>` for the related model `N`.
#[derive(Clone)]
pub(crate) struct Narrowing(Arc<dyn Any + Send + Sync>);

/// A query of the related records, narrowed.
pub(crate) type Narrow<N> = Arc<dyn Fn(Builder<N>) -> Builder<N> + Send + Sync>;

impl Narrowing {
    /// The narrowing of a query of `N`.
    pub(crate) fn new<N: Model>(narrow: Narrow<N>) -> Self {
        Self(Arc::new(narrow))
    }

    /// The narrowing as a query of `N` takes it: none when it was written for another model.
    pub(crate) fn of<N: Model>(&self) -> Option<&Narrow<N>> {
        self.0.downcast_ref::<Narrow<N>>()
    }
}

/// What a field that picks a related record calls each record, as [`Form::record_title`] gives
/// it: a `TitleOf<N>` for the related model `N`.
#[derive(Clone)]
pub(crate) struct Titling(Arc<dyn Any + Send + Sync>);

/// A related record's title.
pub(crate) type TitleOf<N> = Arc<dyn Fn(&N) -> String + Send + Sync>;

impl Titling {
    /// The title of `record`: none when it was written for another model.
    pub(crate) fn of<N: Model>(&self, record: &N) -> Option<String> {
        self.0.downcast_ref::<TitleOf<N>>().map(|title| title(record))
    }
}

/// A field that picks one of a related model's records: the model, by type, which of its
/// records the field offers, and the related column its value is, the key by default.
#[derive(Clone)]
pub(crate) struct Picker {
    pub related: std::any::TypeId,
    pub narrowing: Option<Narrowing>,
    pub owner: Option<crate::relation::Owner>,
    /// What the field calls each record, when not the related resource's title.
    pub title: Option<Titling>,
    /// Whether a new related record may be created from the field.
    pub creatable: bool,
    /// Whether the picked record may be changed from the field.
    pub editable: bool,
    /// It picks any number of records: the links of a many-to-many in `sync(..)`.
    pub many: bool,
}

/// Whether pickers create related records and change the picked one, unless a form or a field
/// says: the panel's [`creatable_pickers`](crate::Panel::creatable_pickers) and
/// [`editable_pickers`](crate::Panel::editable_pickers). Neither by default.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PickerDefaults {
    pub creatable: bool,
    pub editable: bool,
}

/// A field that picks a related record, as the form template draws it.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PickerView {
    /// Where the script asks for the records that match what is typed.
    pub url: String,
    /// Where the form goes, without the script, to choose on a page of its own.
    pub choose: String,
    /// The records are too many to list: the select holds the one picked, and the rest are
    /// asked for.
    pub remote: bool,
    /// The user doesn't see the related records: the field shows the picked one's title.
    pub read_only: Option<String>,
    /// How a new related record is created from the field, when it may be.
    pub create: Option<PickCreate>,
    /// How the picked record is changed from the field, when it may be.
    pub edit: Option<PickEdit>,
}

/// The button beside a picker that creates a related record and picks it.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PickCreate {
    /// The related resource's form, which the script opens in a dialog over this one.
    pub url: String,
    /// Where the form goes without the script: its draft is kept, and the related form opens.
    pub choose: String,
    /// "Create customer".
    pub label: String,
}

/// The button beside a picker that changes the picked record. It shows while the record picked
/// is one the user may change.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PickEdit {
    /// The related resource's form of the record `{key}`, which the script opens in a dialog
    /// over this one.
    pub url: String,
    /// Where the form goes without the script: its draft is kept, and the picked record's form
    /// opens.
    pub choose: String,
    /// "Edit customer".
    pub label: String,
    /// The key of the record picked now, when the user may change it.
    pub key: Option<String>,
}

/// A select of more values than this has a search box.
pub(crate) const SEARCH_ABOVE: usize = 10;

/// Up to this many of an enum's values are ticked in boxes; more are picked in a select with
/// search.
const TICK_UP_TO: usize = 7;

/// What a form's fields need before the input struct reads what was sent: moments on the
/// panel's clock, money typed people's way, lists and maps tidied, fields of several files.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shapes {
    pub moments: Vec<&'static str>,
    pub money: Vec<Money>,
    pub lists: Vec<(&'static str, ListShape)>,
    pub file_lists: Vec<&'static str>,
}

/// A money field's currency and whether the field holds its smallest unit.
#[derive(Clone, Debug)]
pub(crate) struct Money {
    pub field: &'static str,
    pub currency: Currency,
    pub minor: bool,
}

/// A kind of file an upload field offers to choose, written into its `accept` attribute.
///
/// More kinds will be built in, so a `match` on it needs a `_` arm.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FileKind {
    /// Any picture: `image/*`.
    Image,
    /// Any video: `video/*`.
    Video,
    /// Any sound: `audio/*`.
    Audio,
    /// A PDF document.
    Pdf,
    /// Plain text.
    Text,
    /// Values separated by commas.
    Csv,
    /// A ZIP, 7z, RAR, tar or gzip archive.
    Archive,
    /// Another MIME type (`application/x-foo`, `model/*`) or extension (`.docx`), as written.
    /// Make one with [`FileKind::custom`].
    Custom(String),
}

impl FileKind {
    /// Another kind of file: a MIME type such as `application/x-foo` or `model/*`, or an
    /// extension such as `.docx`.
    pub fn custom(kind: impl Into<String>) -> Self {
        Self::Custom(kind.into().trim().to_lowercase())
    }

    /// The kind as the `accept` attribute lists it.
    pub(crate) fn accept(&self) -> &str {
        match self {
            Self::Image => "image/*",
            Self::Video => "video/*",
            Self::Audio => "audio/*",
            Self::Pdf => ".pdf,application/pdf",
            Self::Text => ".txt,text/plain",
            Self::Csv => ".csv,text/csv",
            Self::Archive => ".zip,.7z,.rar,.tar,.gz,application/zip",
            Self::Custom(written) => written,
        }
    }

    /// Whether `written` is a MIME type (`type/subtype`, the subtype maybe `*`) or an extension
    /// (`.` and letters or digits).
    fn is_well_formed(written: &str) -> bool {
        let token = |part: &str| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.' | '_'))
        };
        if let Some(extension) = written.strip_prefix('.') {
            return !extension.is_empty() && extension.chars().all(|c| c.is_ascii_alphanumeric());
        }
        match written.split_once('/') {
            Some((kind, sub)) => token(kind) && (sub == "*" || token(sub)),
            None => false,
        }
    }
}

/// The definition of a resource's form. See the [module](self) for how it is written.
pub struct Form<M: Model> {
    fields: Vec<FieldSpec>,
    /// Blocks waiting for the field named next; at the form's end when none follows.
    blocks: Vec<crate::block::Block>,
    /// The field being described: the last one named.
    current: Option<usize>,
    /// A section announced with [`section`](Self::section), waiting for its first field.
    pending_section: Option<(String, Option<String>, Option<Columns>)>,
    /// The form's columns, when it sets them; the panel's otherwise.
    columns: Option<Columns>,
    /// Whether its pickers create related records and change the picked one, when the form
    /// says; the panel's otherwise.
    creatable: Option<bool>,
    editable: Option<bool>,
    /// Whether a click beside its dialog closes it, and whether leaving it with changes asks
    /// first, when the form says; the panel's otherwise.
    click_away: Option<bool>,
    unsaved: Option<bool>,
    create_in: Place,
    edit_in: Place,
    /// Where it goes once saved, when the form says; the panel's otherwise.
    after_create: Option<AfterSave>,
    after_update: Option<AfterSave>,
    /// Whether the form for a new record offers "Create & create another".
    create_another: bool,
    /// Buttons in fields' boxes that run actions.
    affixes: Vec<Affix<M>>,
    /// The relations the resource names, which [`field`](Self::field) may name a field by;
    /// `None` for an action's form, which edits no record's relations.
    relations: Option<Vec<RelationSpec>>,
    /// The fields only the form for a new record has, and those only the form for a record
    /// has, when the resource saves them through two input structs.
    create_only: Vec<&'static str>,
    edit_only: Vec<&'static str>,
    model: PhantomData<fn() -> M>,
}

/// What [`Form::field`] takes: a column of the model, `Post::title`, or a relation of the model
/// the resource lists in `relations(..)`, `Post::author`. `K` tells the two apart and is never
/// written.
pub trait FieldOf<M: Model, K> {
    /// The input struct's field it names, and the label the field gets unless it has one.
    #[doc(hidden)]
    fn field(self, relations: Option<&[RelationSpec]>) -> Result<(&'static str, Option<String>), String>;
}

/// Tells [`FieldOf`] a column of the model.
pub struct ByColumn<T>(PhantomData<fn() -> T>);

/// Tells [`FieldOf`] a relation of the model.
pub struct ByRelation;

impl<M: Model, T> FieldOf<M, ByColumn<T>> for Column<M, T> {
    fn field(self, _relations: Option<&[RelationSpec]>) -> Result<(&'static str, Option<String>), String> {
        Ok((self.name(), None))
    }
}

impl<M: Model, F: IntoHas<M> + 'static> FieldOf<M, ByRelation> for F {
    fn field(self, relations: Option<&[RelationSpec]>) -> Result<(&'static str, Option<String>), String> {
        let Some(relations) = relations else {
            return Err("names a relation, which only a resource's own form picks from; name the input's field with `field_named(..)`".into());
        };
        let Some(relation) = RelationSpec::find(relations, std::any::TypeId::of::<F>()) else {
            return Err("names a relation its resource doesn't list; name it in the attribute: `relations(..)`".into());
        };
        match relation.kind {
            RelationKind::BelongsTo { foreign_key, .. } => Ok((foreign_key, Some(words(relation.name)))),
            RelationKind::ManyToMany { synced: true, .. } => Ok((relation.name, None)),
            _ => Err(format!(
                "names `{}`, which is neither a belongs-to nor a many-to-many in `sync(..)`: a field holds the key a belongs-to sets, or the keys a many-to-many links to",
                relation.name
            )),
        }
    }
}

/// An action on a button in a field's box.
pub(crate) struct Affix<M: Model> {
    pub field: &'static str,
    /// At the box's start rather than its end.
    pub prefix: bool,
    pub spec: Spec<M>,
}

impl FieldSpec {
    /// A field shown as its kind asks, under `label` or its name in words.
    fn of(field: Field, label: Option<String>) -> Self {
        FieldSpec {
            label,
            field,
            helper: None,
            placeholder: None,
            rows: None,
            wide: false,
            span: None,
            section: None,
            blocks: Vec::new(),
            disk: "public".into(),
            directory: None,
            accept: Vec::new(),
            money: None,
            when: None,
            markdown: false,
            searchable: false,
            marks: Marks::default(),
            options: None,
            record_title: None,
            creatable: None,
            editable: None,
            per_form: None,
        }
    }
}

/// A form of a page of the application's own: the fields of its input struct, the values it
/// starts from, its columns and its button.
pub(crate) struct PageForm {
    pub fields: Vec<FieldSpec>,
    pub values: serde_json::Map<String, serde_json::Value>,
    pub columns: Option<Columns>,
    pub submit: Option<String>,
    /// The handler that takes what it sends; without one, the page's `submit` does.
    pub run: Option<crate::page::Run>,
    /// What the form is known by among the page's forms: its handler's name.
    pub key: Option<String>,
    /// The field being described: the last one named.
    current: Option<usize>,
    /// A section announced, waiting for the field named next.
    pending_section: Option<(String, Option<String>, Option<Columns>)>,
    /// Its input struct's name, for what stops it.
    input: &'static str,
}

impl PageForm {
    /// The form of `T`'s fields, empty.
    pub(crate) fn of<T: serde::de::DeserializeOwned>() -> Self {
        Self {
            fields: probe::fields::<T>()
                .into_iter()
                .map(|field| FieldSpec::of(field, None))
                .collect(),
            values: serde_json::Map::new(),
            columns: None,
            submit: None,
            run: None,
            key: None,
            current: None,
            pending_section: None,
            input: std::any::type_name::<T>().rsplit("::").next().unwrap_or_default(),
        }
    }

    /// Names the field described next; it takes a section announced before it.
    ///
    /// # Panics
    ///
    /// When the input struct has no field of that name, as `#[derive(navis::Fields)]` can't let
    /// happen.
    pub(crate) fn select(&mut self, name: &str, input: &str) {
        let Some(at) = self.fields.iter().position(|spec| spec.field.name == name) else {
            panic!("Navis: the form of `{input}` names the field `{name}`, which it doesn't have");
        };
        if let Some(section) = self.pending_section.take() {
            self.fields[at].section = Some(section);
        }
        self.current = Some(at);
    }

    fn last(&mut self) -> &mut FieldSpec {
        let at = self
            .current
            .unwrap_or_else(|| panic!("Navis: a page's form sets a field option before naming a field"));
        &mut self.fields[at]
    }

    pub(crate) fn label(&mut self, text: String) {
        self.last().label = Some(text);
    }

    pub(crate) fn helper(&mut self, text: String) {
        self.last().helper = Some(text);
    }

    pub(crate) fn placeholder(&mut self, text: String) {
        self.last().placeholder = Some(text);
    }

    pub(crate) fn textarea(&mut self) {
        self.last().rows = Some(4);
    }

    pub(crate) fn wide(&mut self) {
        self.last().wide = true;
    }

    pub(crate) fn span(&mut self, columns: Columns) {
        self.last().span = Some(columns);
    }

    pub(crate) fn section(&mut self, heading: String) {
        self.pending_section = Some((heading, None, None));
    }

    pub(crate) fn section_description(&mut self, text: String) {
        match self.pending_section.as_mut() {
            Some(section) => section.1 = Some(text),
            None => panic!("Navis: a page's form gives a section a description before `.section(..)`"),
        }
    }

    /// Stops when the form can't be shown as written: a section started with no field after it.
    pub(crate) fn check_sections(&self) {
        assert!(
            self.pending_section.is_none(),
            "Navis: the page's form of `{}` starts a section and names no field after it",
            self.input
        );
    }

    /// Stops when a field spans more columns than the form has, `panel` being the panel's.
    pub(crate) fn check_columns(&self, panel: u8) {
        let form = format!("the page's form of `{}`", self.input);
        check_spans(&self.fields, self.columns.map_or(panel, Columns::count), &form);
    }

    /// Its sections, as the panel's forms draw them.
    pub(crate) fn view(&self, names: &Names<'_>, zone: &TimeZone) -> Vec<SectionView> {
        let read = |spec: &FieldSpec| self.values.get(spec.field.name).and_then(json_scalar);
        sections_of(&self.fields, (&[], &[], &[]), self.columns, &read, names, zone)
    }
}

/// Stops when a field of `fields` spans more columns than its section has; `columns` is the
/// form's, for a section that sets none, and `form` names the form.
fn check_spans(fields: &[FieldSpec], columns: u8, form: &str) {
    let mut section: Option<&(String, Option<String>, Option<Columns>)> = None;
    for spec in fields {
        if spec.section.is_some() {
            section = spec.section.as_ref();
        }
        let Some(span) = spec.span else { continue };
        let columns = section.and_then(|section| section.2).map_or(columns, Columns::count);
        let place = section.map_or_else(
            || "the form".to_owned(),
            |section| format!("its section “{}”", section.0),
        );
        assert!(
            span.count() <= columns,
            "Navis: the field `{}` of {form} spans {} columns, but {place} has {columns}; give it fewer, or give the section more with `.columns(..)`",
            spec.field.name,
            span.count(),
        );
    }
}

impl std::fmt::Debug for PageForm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PageForm")
            .field("fields", &self.fields.len())
            .finish_non_exhaustive()
    }
}

/// A value a resource's `create` or `edit` starts a field of `kind` from, as a record's column
/// would hold it: a date, a time or a moment written as text is read back as one, so the field
/// shows it as it shows the record's.
fn start_scalar(value: &serde_json::Value, kind: &FieldKind) -> Option<Scalar> {
    let scalar = json_scalar(value)?;
    let Scalar::Text(text) = &scalar else {
        return Some(scalar);
    };
    let read = match kind {
        FieldKind::Date => text.parse().ok().map(Scalar::Date),
        FieldKind::Time => text.parse().ok().map(Scalar::Time),
        FieldKind::DateTime => text.parse().ok().map(Scalar::DateTime),
        FieldKind::Moment => text.parse().ok().map(Scalar::Moment),
        _ => None,
    };
    Some(read.unwrap_or(scalar))
}

/// A value of the JSON a page fills its form from, as a record's column would hold it.
fn json_scalar(value: &serde_json::Value) -> Option<Scalar> {
    Some(match value {
        serde_json::Value::Null => return None,
        serde_json::Value::Bool(flag) => Scalar::Boolean(*flag),
        serde_json::Value::Number(number) => match number.as_i64() {
            Some(whole) => Scalar::Integer(whole.into()),
            None => Scalar::Number(number.as_f64()?),
        },
        serde_json::Value::String(text) => Scalar::Text(text.clone()),
        other => Scalar::Json(other.clone()),
    })
}

/// A field's action, as the form template draws its button.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct AffixView {
    /// Its part of the address, after the field's name.
    pub slug: String,
    pub label: String,
    pub icon: Option<Icon>,
    /// The question asked before it runs.
    pub confirm: Option<String>,
    /// What running it does, said under the question.
    pub explain: Option<String>,
    pub color: &'static str,
}

impl<M: Model> Form<M> {
    /// The form generated from the input struct's fields. The key of a listed belongs-to is
    /// labelled by its relation: `author_id` reads "Author".
    pub(crate) fn generated(fields: Vec<Field>, relations: Option<Vec<RelationSpec>>) -> Self {
        let relation_label = |name: &str| {
            relations.iter().flatten().find_map(|relation| match relation.kind {
                RelationKind::BelongsTo { foreign_key, .. } if foreign_key == name => Some(words(relation.name)),
                _ => None,
            })
        };
        let fields = fields
            .into_iter()
            .map(|field| {
                let label = relation_label(field.name);
                FieldSpec::of(field, label)
            })
            .collect();
        Self {
            fields,
            blocks: Vec::new(),
            current: None,
            pending_section: None,
            columns: None,
            creatable: None,
            editable: None,
            click_away: None,
            unsaved: None,
            create_in: Place::Page,
            edit_in: Place::Page,
            after_create: None,
            after_update: None,
            create_another: true,
            affixes: Vec::new(),
            relations,
            create_only: Vec::new(),
            edit_only: Vec::new(),
            model: PhantomData,
        }
    }

    /// The same form, whose fields `create_only` show only for a new record and `edit_only`
    /// only for a record: a resource's two input structs as one form.
    pub(crate) fn apart(mut self, create_only: Vec<&'static str>, edit_only: Vec<&'static str>) -> Self {
        self.create_only = create_only;
        self.edit_only = edit_only;
        self
    }

    /// The password fields of the form for a record.
    pub(crate) fn password_fields(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| control(&spec.field) == Some("password") && !self.create_only.contains(&spec.field.name))
            .map(|spec| spec.field.name)
            .collect()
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

    /// Where the form for a new record goes once the record is created: back where it was
    /// opened from by default, or as the panel's
    /// [`after_create`](crate::Panel::after_create) says.
    ///
    /// ```ignore
    /// form.after_create(AfterSave::View).after_update(AfterSave::Back)
    /// ```
    #[must_use]
    pub const fn after_create(mut self, after: AfterSave) -> Self {
        self.after_create = Some(after);
        self
    }

    /// Where the form for a record goes once it is saved: back where it was opened from by
    /// default, or as the panel's [`after_update`](crate::Panel::after_update) says.
    #[must_use]
    pub const fn after_update(mut self, after: AfterSave) -> Self {
        self.after_update = Some(after);
        self
    }

    /// Takes "Create & create another" away from the form for a new record.
    #[must_use]
    pub const fn without_create_another(mut self) -> Self {
        self.create_another = false;
        self
    }

    /// Where the form goes once saved, when it says: for an existing record when `editing`.
    pub(crate) const fn after_save(&self, editing: bool) -> Option<AfterSave> {
        if editing { self.after_update } else { self.after_create }
    }

    /// Whether the form for a new record offers "Create & create another".
    pub(crate) const fn creates_another(&self) -> bool {
        self.create_another
    }

    /// Names the field that fills this column, `.field(Post::title)`, or the foreign key of a
    /// belongs-to the resource lists in `relations(..)`, `.field(Post::author)`. The methods that
    /// follow change this field.
    ///
    /// # Panics
    ///
    /// When the input struct has no field of that name, or the relation isn't listed or isn't a
    /// belongs-to.
    #[must_use]
    #[track_caller]
    pub fn field<C: FieldOf<M, K>, K>(self, column: C) -> Self {
        let (name, label) = match column.field(self.relations.as_deref()) {
            Ok(found) => found,
            Err(problem) if self.relations.is_none() => {
                panic!("Navis: an action's form on `{}` {problem}", M::META.name)
            }
            Err(problem) => panic!("Navis: the form of `{}` {problem}", M::META.name),
        };
        let form = self.field_named(name);
        match label {
            Some(label) => form.default_label(label),
            None => form,
        }
    }

    /// Which of the related records the belongs-to's field offers, from the related resource's
    /// own, which its scope already narrows:
    ///
    /// ```ignore
    /// form.field(Post::author).options(|users: Builder<User>| users.filter(User::is_admin.eq(true)))
    /// ```
    ///
    /// # Panics
    ///
    /// When the field isn't the key of a belongs-to the resource lists, or `N` isn't the model the
    /// relation leads to.
    #[must_use]
    #[track_caller]
    pub fn options<N: Model>(mut self, narrow: impl Fn(Builder<N>) -> Builder<N> + Send + Sync + 'static) -> Self {
        self.check_related::<N>("options");
        let narrow: Narrow<N> = Arc::new(narrow);
        self.last().options = Some(Narrowing(Arc::new(narrow)));
        self
    }

    /// What the field calls each related record it offers, in its list, its search results, the
    /// page it is chosen on without the script, and where it is only shown; the related
    /// resource's title otherwise:
    ///
    /// ```ignore
    /// form.field(Order::customer).record_title(|customer: &Customer| format!("{} — {}", customer.name, customer.city))
    /// ```
    ///
    /// # Panics
    ///
    /// When the field isn't the key of a belongs-to the resource lists, or `N` isn't the model the
    /// relation leads to.
    #[must_use]
    #[track_caller]
    pub fn record_title<N: Model>(mut self, title: impl Fn(&N) -> String + Send + Sync + 'static) -> Self {
        self.check_related::<N>("record titles");
        let title: TitleOf<N> = Arc::new(title);
        self.last().record_title = Some(Titling(Arc::new(title)));
        self
    }

    /// Whether the belongs-to's field offers a button that creates a related record, in the
    /// related resource's own form (a dialog over this one, a page of its own without the
    /// script), and picks it, keeping what this form holds. It shows only to users who may
    /// create such a record. The field's word wins over the form's
    /// ([`creatable_pickers`](Self::creatable_pickers)), which wins over the panel's.
    ///
    /// ```ignore
    /// form.field(Order::customer).creatable(true)
    /// ```
    ///
    /// # Panics
    ///
    /// When the field isn't the key of a belongs-to the resource lists.
    #[must_use]
    #[track_caller]
    pub fn creatable(mut self, on: bool) -> Self {
        self.check_picker("creatable");
        self.last().creatable = Some(on);
        self
    }

    /// Whether the belongs-to's field offers a button that changes the picked record in the
    /// related resource's own form (a dialog over this one, a page of its own without the
    /// script); once saved, the picker shows the record's new title, and this form keeps what
    /// it holds. It shows while the record picked is one the user may change. The field's word
    /// wins over the form's ([`editable_pickers`](Self::editable_pickers)), which wins over the
    /// panel's.
    ///
    /// ```ignore
    /// form.field(Order::customer).editable(true)
    /// ```
    ///
    /// # Panics
    ///
    /// When the field isn't the key of a belongs-to the resource lists.
    #[must_use]
    #[track_caller]
    pub fn editable(mut self, on: bool) -> Self {
        self.check_picker("editable");
        self.last().editable = Some(on);
        self
    }

    /// Whether the form's pickers create related records ([`creatable`](Self::creatable)),
    /// unless a field says; the panel's
    /// [`creatable_pickers`](crate::Panel::creatable_pickers) otherwise.
    #[must_use]
    pub fn creatable_pickers(mut self, on: bool) -> Self {
        self.creatable = Some(on);
        self
    }

    /// Whether a click on the dimmed page beside the form's dialog or drawer closes it, as
    /// Escape does: on by default, or as the panel's
    /// [`close_on_click_away`](crate::Panel::close_on_click_away) says. A form with changes asks
    /// before it closes, when it [warns](Self::warn_unsaved).
    #[must_use]
    pub fn close_on_click_away(mut self, on: bool) -> Self {
        self.click_away = Some(on);
        self
    }

    /// Whether leaving the form with changes not saved asks first: closing its dialog, following
    /// a link, going back, reloading or closing the tab. On by default, or as the panel's
    /// [`warn_unsaved`](crate::Panel::warn_unsaved) says.
    #[must_use]
    pub fn warn_unsaved(mut self, on: bool) -> Self {
        self.unsaved = Some(on);
        self
    }

    /// What the form says of [`close_on_click_away`](Self::close_on_click_away) and
    /// [`warn_unsaved`](Self::warn_unsaved), if anything.
    pub(crate) fn guards(&self) -> (Option<bool>, Option<bool>) {
        (self.click_away, self.unsaved)
    }

    /// Whether the form's pickers change the picked record ([`editable`](Self::editable)),
    /// unless a field says; the panel's [`editable_pickers`](crate::Panel::editable_pickers)
    /// otherwise.
    #[must_use]
    pub fn editable_pickers(mut self, on: bool) -> Self {
        self.editable = Some(on);
        self
    }

    /// Stops at start unless the field being described is the key of a listed belongs-to, which
    /// `what` the form makes it.
    #[track_caller]
    fn check_picker(&mut self, what: &str) {
        let field = self.last().field.name;
        let picks = self.relations.iter().flatten().any(
            |relation| matches!(&relation.kind, RelationKind::BelongsTo { foreign_key, .. } if *foreign_key == field),
        );
        assert!(
            picks,
            "Navis: the form of `{}` makes `{field}` {what}, which only the key of a belongs-to in `relations(..)` is",
            M::META.name
        );
    }

    /// Stops at start unless the field being described is the key of a listed belongs-to to `N`,
    /// which `what` is given for.
    #[track_caller]
    fn check_related<N: Model>(&mut self, what: &str) {
        let model_name = M::META.name;
        let field = self.last().field.name;
        let related = self
            .relations
            .iter()
            .flatten()
            .find_map(|relation| match (&relation.kind, relation.related) {
                (RelationKind::BelongsTo { foreign_key, .. }, Related::Model { model, name })
                    if *foreign_key == field =>
                {
                    Some((model, name))
                }
                (RelationKind::ManyToMany { synced: true, .. }, Related::Model { model, name })
                    if relation.name == field =>
                {
                    Some((model, name))
                }
                _ => None,
            });
        let Some((model, name)) = related else {
            panic!(
                "Navis: the form of `{model_name}` gives `{field}` {what}, which only the key of a belongs-to in `relations(..)` or a many-to-many in `sync(..)` takes"
            );
        };
        assert!(
            model == std::any::TypeId::of::<N>(),
            "Navis: the form of `{model_name}` gives `{field}` {what} of `{}`; its relation leads to `{name}`",
            N::META.name
        );
    }

    /// The fields that pick a related record.
    pub(crate) fn picker_fields(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .map(|spec| spec.field.name)
            .filter(|name| self.picker(name, PickerDefaults::default()).is_some())
            .collect()
    }

    /// The picker of the field `name`: the key of a belongs-to the resource lists, or the keys of
    /// a many-to-many in `sync(..)`. `defaults` are the panel's, for what neither the field nor
    /// the form says.
    pub(crate) fn picker(&self, name: &str, defaults: PickerDefaults) -> Option<Picker> {
        let spec = self.fields.iter().find(|spec| spec.field.name == name)?;
        self.relations
            .iter()
            .flatten()
            .find_map(|relation| match (&relation.kind, relation.related) {
                (RelationKind::BelongsTo { foreign_key, owner }, Related::Model { model, .. })
                    if *foreign_key == name =>
                {
                    Some(Picker {
                        related: model,
                        narrowing: spec.options.clone(),
                        owner: *owner,
                        title: spec.record_title.clone(),
                        creatable: spec.creatable.or(self.creatable).unwrap_or(defaults.creatable),
                        editable: spec.editable.or(self.editable).unwrap_or(defaults.editable),
                        many: false,
                    })
                }
                (RelationKind::ManyToMany { synced: true, .. }, Related::Model { model, .. })
                    if relation.name == name =>
                {
                    Some(Picker {
                        related: model,
                        narrowing: spec.options.clone(),
                        owner: None,
                        title: spec.record_title.clone(),
                        creatable: false,
                        editable: false,
                        many: true,
                    })
                }
                _ => None,
            })
    }

    /// The fields that hold the links of a many-to-many in `sync(..)`, written once the record is
    /// saved, not as its own lists.
    pub(crate) fn link_fields(&self) -> Vec<&'static str> {
        self.relations
            .iter()
            .flatten()
            .filter(|relation| matches!(relation.kind, RelationKind::ManyToMany { synced: true, .. }))
            .map(|relation| relation.name)
            .collect()
    }

    /// The label of the field being described, unless it has one.
    fn default_label(mut self, label: String) -> Self {
        let field = self.last();
        if field.label.is_none() {
            field.label = Some(label);
        }
        self
    }

    /// Names a field of the input struct that isn't a column of the model.
    ///
    /// # Panics
    ///
    /// When the input struct has no field of that name.
    #[must_use]
    #[track_caller]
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
        self.fields[at].blocks.append(&mut self.blocks);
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

    /// Shows the field in both forms but never sends it: the form for a record shows the
    /// record's value, the form for a new record what it starts with. For a value only the
    /// application writes, such as an order's number. A value sent for it anyway is dropped
    /// before the input struct reads it, so it is never saved; the input struct must let it be
    /// left out, as an `Option` or a `Sometimes`, which is checked at start.
    ///
    /// ```ignore
    /// form.field(Order::number).disabled()
    /// ```
    ///
    /// # Panics
    ///
    /// On an action's form, which has one form only.
    #[must_use]
    #[track_caller]
    pub fn disabled(self) -> Self {
        self.on_forms(PerForm::Disabled)
    }

    /// Set in the form for a new record, then shown but not sent in the form for a record:
    /// a slug, a SKU, an email that never changes. A value sent for it from the form for a
    /// record is dropped before the input struct reads it, so the update's input struct must let
    /// it be left out: a `Sometimes`, which keeps the record's value (an `Option` would write
    /// `None`), or no field of that name at all. That is checked at start.
    ///
    /// ```ignore
    /// form.field(Post::slug).disabled_on_edit()
    /// ```
    ///
    /// With two input structs, a field only the store's has is left out of the form for a
    /// record; this shows it there, disabled.
    ///
    /// # Panics
    ///
    /// On an action's form, which has one form only.
    #[must_use]
    #[track_caller]
    pub fn disabled_on_edit(self) -> Self {
        self.on_forms(PerForm::DisabledOnEdit)
    }

    /// Only in the form for a new record, such as a first password. The form for a record
    /// neither shows nor sends it, and a value sent for it there anyway is dropped, so the
    /// update's input struct must let it be left out (`Option` or `Sometimes`), as is checked
    /// at start. With two input structs a field only the store's has is there already.
    ///
    /// # Panics
    ///
    /// On an action's form, which has one form only.
    #[must_use]
    #[track_caller]
    pub fn only_on_create(self) -> Self {
        self.on_forms(PerForm::OnlyOnCreate)
    }

    /// Only in the form for a record, such as notes about it. The form for a new record
    /// neither shows nor sends it, and a value sent for it there anyway is dropped, so the
    /// store's input struct must let it be left out (`Option` or `Sometimes`), as is checked at
    /// start.
    ///
    /// # Panics
    ///
    /// On an action's form, which has one form only.
    #[must_use]
    #[track_caller]
    pub fn only_on_edit(self) -> Self {
        self.on_forms(PerForm::OnlyOnEdit)
    }

    #[track_caller]
    fn on_forms(mut self, per_form: PerForm) -> Self {
        if self.relations.is_none() {
            let field = self.last().field.name;
            panic!(
                "Navis: an action's form on `{}` makes `{field}` {}, but it has one form only; a field it shouldn't send belongs out of the action's input struct",
                M::META.name,
                per_form.method()
            );
        }
        self.last().per_form = Some(per_form);
        self
    }

    /// Whether the form for a record, when `editing`, or for a new record, shows the field.
    fn shows(&self, spec: &FieldSpec, editing: bool) -> bool {
        let name = spec.field.name;
        match spec.per_form {
            Some(PerForm::Disabled) => true,
            Some(PerForm::DisabledOnEdit) => editing || !self.edit_only.contains(&name),
            Some(PerForm::OnlyOnCreate) => !editing,
            Some(PerForm::OnlyOnEdit) => editing,
            None if editing => !self.create_only.contains(&name),
            None => !self.edit_only.contains(&name),
        }
    }

    /// The fields the form for a record, when `editing`, or for a new record, doesn't show.
    fn hidden_in(&self, editing: bool) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| !self.shows(spec, editing))
            .map(|spec| spec.field.name)
            .collect()
    }

    /// The fields the form for a record, when `editing`, or for a new record, shows disabled.
    fn disabled_in(&self, editing: bool) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| spec.per_form.is_some_and(|per_form| !per_form.sends(editing)) && self.shows(spec, editing))
            .map(|spec| spec.field.name)
            .collect()
    }

    /// The fields the form for a record, when `editing`, or for a new record, doesn't send:
    /// those it doesn't show and those it shows disabled. A value sent for one anyway is
    /// dropped before the input struct reads it.
    pub(crate) fn unsent(&self, editing: bool) -> Vec<&'static str> {
        let mut unsent = self.hidden_in(editing);
        unsent.extend(self.disabled_in(editing));
        unsent
    }

    /// The fields whose place in the two forms the resource's form says, with what it says.
    pub(crate) fn per_form(&self) -> impl Iterator<Item = (&'static str, PerForm)> + '_ {
        self.fields
            .iter()
            .filter_map(|spec| Some((spec.field.name, spec.per_form?)))
    }

    /// Whether, of the resource's two input structs, only that of the form for a record has the
    /// field, when `editing`, or only that of the form for a new record.
    pub(crate) fn only_in(&self, name: &str, editing: bool) -> bool {
        if editing {
            self.edit_only.contains(&name)
        } else {
            self.create_only.contains(&name)
        }
    }

    /// Edits the text in a box of several lines that grows with it.
    #[must_use]
    pub fn textarea(mut self) -> Self {
        self.last().rows = Some(4);
        self
    }

    /// Edits the text as markdown: a box with buttons for bold, links, lists and the rest, their
    /// keys (Ctrl+B, Ctrl+I, Ctrl+K), and a preview of how it reads. The field takes the form's
    /// whole width.
    ///
    /// # Panics
    ///
    /// When the field isn't text.
    #[must_use]
    pub fn markdown(mut self) -> Self {
        let model = M::META.name;
        let spec = self.last();
        assert!(
            spec.field.kind == FieldKind::Text,
            "Navis: the form of `{model}` edits `{}` as markdown, which isn't text",
            spec.field.name
        );
        spec.markdown = true;
        spec.rows = Some(10);
        spec.wide = true;
        self
    }

    /// Picks the field's value in a list with a search box, as a select of more than ten values
    /// is anyway; a list of an enum's values, ticked in boxes up to seven, becomes such a list
    /// too.
    ///
    /// # Panics
    ///
    /// When the field isn't one or several of an enum's values.
    #[must_use]
    pub fn searchable(mut self) -> Self {
        let model = M::META.name;
        let spec = self.last();
        let choices = match &spec.field.kind {
            FieldKind::Choice(_) => true,
            FieldKind::List(item) => matches!(**item, FieldKind::Choice(_)),
            _ => false,
        };
        assert!(
            choices,
            "Navis: the form of `{model}` searches the values of `{}`, which isn't one of an enum's values",
            spec.field.name
        );
        spec.searchable = true;
        self
    }

    /// Gives the field the form's whole width.
    #[must_use]
    pub fn wide(mut self) -> Self {
        self.last().wide = true;
        self
    }

    /// Edits an amount of money in `currency`, such as [`Currency::USD`], with its code
    /// beside the box. The field holds the amount: a decimal, or text a decimal is read from.
    ///
    /// # Panics
    ///
    /// When the field holds neither a number nor text.
    #[must_use]
    pub fn money(mut self, currency: Currency) -> Self {
        let model = M::META.name;
        let spec = self.last();
        assert!(
            matches!(
                spec.field.kind,
                FieldKind::Integer | FieldKind::Number | FieldKind::Text
            ),
            "Navis: the form of `{model}` edits `{}` as money, which holds no number",
            spec.field.name
        );
        spec.money = Some(Money {
            field: spec.field.name,
            currency,
            minor: false,
        });
        self
    }

    /// Edits money the field keeps in the currency's smallest unit, such as cents: the user
    /// types `19.99` and the field gets `1999`; yen have no smaller unit, so `500` stays `500`.
    ///
    /// # Panics
    ///
    /// When the field isn't a whole number.
    #[must_use]
    pub fn money_minor(mut self, currency: Currency) -> Self {
        let model = M::META.name;
        let spec = self.last();
        assert!(
            spec.field.kind == FieldKind::Integer,
            "Navis: the form of `{model}` keeps `{}` in a currency's smallest unit, which needs a whole number",
            spec.field.name
        );
        spec.money = Some(Money {
            field: spec.field.name,
            currency,
            minor: true,
        });
        self
    }

    /// The money fields.
    /// Each field's name and its label in the reader's language, as the form shows it.
    pub(crate) fn labels(&self, names: &crate::i18n::Names<'_>) -> Vec<(&'static str, String)> {
        self.fields
            .iter()
            .map(|spec| (spec.field.name, names.field(spec.field.name, spec.label.as_deref())))
            .collect()
    }

    pub(crate) fn money_fields(&self) -> Vec<Money> {
        self.fields.iter().filter_map(|spec| spec.money.clone()).collect()
    }

    /// Shows the field only while another field holds `value`: a box ticked (`true`), a choice
    /// made (`Status::Draft`), a word typed. Called again for the same field, any of the values
    /// shows it. While hidden the field isn't sent, so the input struct must let it be missing:
    /// an `Option`, or a rule such as `required_if`.
    ///
    /// ```ignore
    /// form.field(Product::released_on).visible_when(Product::status, Status::Active)
    /// ```
    ///
    /// # Panics
    ///
    /// When the input struct has no field for that column, or the field shows itself.
    #[must_use]
    pub fn visible_when<T: Serialize>(mut self, column: Column<M, T>, value: T) -> Self {
        let model = M::META.name;
        let other = column.name();
        let Some(other) = self
            .fields
            .iter()
            .map(|spec| spec.field.name)
            .find(|name| *name == other)
        else {
            panic!(
                "Navis: the form of `{model}` shows a field when `{other}` has a value, but its input struct has no `{other}`"
            );
        };
        let sent = match serde_json::to_value(&value) {
            Ok(serde_json::Value::Bool(flag)) => if flag { "1" } else { "0" }.to_owned(),
            Ok(serde_json::Value::String(text)) => text,
            Ok(other) => other.to_string(),
            Err(error) => {
                panic!("Navis: the form of `{model}` shows a field when `{other}` has a value it can't write: {error}")
            }
        };
        let spec = self.last();
        assert!(
            spec.field.name != other,
            "Navis: the form of `{model}` shows `{other}` only when `{other}` itself has a value"
        );
        match &mut spec.when {
            Some((field, values)) if *field == other => values.push(sent),
            when => *when = Some((other, vec![sent])),
        }
        self
    }

    fn file_field(&mut self, option: &str) -> &mut FieldSpec {
        let model = M::META.name;
        let spec = self.last();
        assert!(
            is_file(&spec.field.kind),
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

    /// The kind of file the browser offers to choose, such as [`FileKind::Image`]; called again,
    /// any of the kinds. It only helps the user pick: the input struct's rules decide what is
    /// accepted.
    ///
    /// ```ignore
    /// form.field(Product::manual).accept(FileKind::Pdf).accept(FileKind::custom(".docx"))
    /// ```
    ///
    /// # Panics
    ///
    /// When the field isn't a file field, or a [`FileKind::custom`] kind is neither a MIME type
    /// nor an extension.
    #[must_use]
    pub fn accept(mut self, kind: FileKind) -> Self {
        let model = M::META.name;
        let spec = self.file_field("accept");
        if let FileKind::Custom(written) = &kind {
            assert!(
                FileKind::is_well_formed(written),
                "Navis: the form of `{model}` offers `{written}` on `{}`, which is neither a MIME type \
                 such as `application/x-foo` nor an extension such as `.foo`",
                spec.field.name
            );
        }
        spec.accept.push(kind);
        self
    }

    /// Where each file field keeps its files; `slug` is the default directory.
    pub(crate) fn shelves(&self, slug: &str) -> Vec<upload::Shelf> {
        self.fields
            .iter()
            .filter(|spec| is_file(&spec.field.kind))
            .map(|spec| upload::Shelf {
                field: spec.field.name,
                disk: spec.disk.clone(),
                directory: spec.directory.clone().unwrap_or_else(|| slug.to_owned()),
            })
            .collect()
    }

    /// The input struct's lists and maps, which go into JSON columns. A list of files is not one.
    pub(crate) fn lists(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.fields
            .iter()
            .filter(|spec| match &spec.field.kind {
                FieldKind::List(item) => **item != FieldKind::File,
                FieldKind::Map(_) => true,
                _ => false,
            })
            .map(|spec| spec.field.name)
    }

    /// The lists and maps a form edits, and how.
    pub(crate) fn list_shapes(&self) -> Vec<(&'static str, ListShape)> {
        self.fields
            .iter()
            .filter_map(|spec| Some((spec.field.name, list_shape(&spec.field.kind)?)))
            .collect()
    }

    /// The fields of several files.
    pub(crate) fn file_lists(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| matches!(&spec.field.kind, FieldKind::List(item) if **item == FieldKind::File))
            .map(|spec| spec.field.name)
            .collect()
    }

    /// The fields a draft of the form never keeps in the session: a password, whatever it is
    /// drawn as, a field whose name says it holds a secret, and files.
    pub(crate) fn unkept_fields(&self) -> Vec<&'static str> {
        self.fields
            .iter()
            .filter(|spec| {
                let field = &spec.field;
                control(field) == Some("password") || crate::table::list::is_secret(field.name) || is_file(&field.kind)
            })
            .map(|spec| spec.field.name)
            .collect()
    }

    /// The input struct's file fields, of one file or several.
    pub(crate) fn files(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.fields
            .iter()
            .filter(|spec| is_file(&spec.field.kind))
            .map(|spec| spec.field.name)
    }

    /// A block among the fields, before the field named next, in its section; at the form's
    /// end when none follows: `.field(Product::price).block(Callout::new("Prices include
    /// tax")).field(Product::stock)`. A field's settings name a field first.
    #[must_use]
    pub fn block(mut self, block: impl Into<crate::block::Block>) -> Self {
        self.blocks.push(block.into());
        self.current = None;
        self
    }

    /// Starts a section at the field named next; it runs to the next section or the form's end.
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
                "Navis: the form of `{}` describes a section before starting one",
                M::META.name
            );
        };
        section.1 = Some(text.into());
        self
    }

    /// How many columns the fields are laid out in: the form's, when given before any field
    /// or section is named, or the section's, right after [`section`](Self::section). The
    /// panel's [`form_columns`](crate::Panel::form_columns) otherwise.
    ///
    /// ```ignore
    /// form.columns(Columns::One)                          // this form
    ///     .section("Price and stock").columns(Columns::Three)  // this section
    /// ```
    ///
    /// # Panics
    ///
    /// When a field was named since the last section started, so it isn't clear what the
    /// columns are for.
    #[must_use]
    pub fn columns(mut self, columns: Columns) -> Self {
        if let Some(section) = &mut self.pending_section {
            section.2 = Some(columns);
            return self;
        }
        assert!(
            self.current.is_none(),
            "Navis: the form of `{}` sets columns after naming a field; give the form's before its first field, or a section's right after `.section(..)`",
            M::META.name
        );
        self.columns = Some(columns);
        self
    }

    /// How many of its section's columns the field takes; one by default.
    /// [`wide`](Self::wide) takes them all, however many there are.
    ///
    /// # Panics
    ///
    /// At start, when the field spans more columns than its section has.
    #[must_use]
    pub fn span(mut self, columns: Columns) -> Self {
        self.last().span = Some(columns);
        self
    }

    /// Stops at start when a field spans more columns than its section has, `panel` being the
    /// panel's columns.
    pub(crate) fn check_columns(&self, panel: Columns, form: &str) {
        check_spans(&self.fields, self.columns.map_or(panel.count(), Columns::count), form);
    }

    /// A button at the end of the field's box that runs `action` on the form as it is now,
    /// such as one that generates a code. Its [`Done::set`](crate::Done::set) fills fields of
    /// the form, which the user then saves or not; with the script the form changes in place,
    /// without it the form is sent and comes back with the values and what the user typed. The
    /// action runs with [`Action::run_form`] and is allowed as the form is: by the policy's
    /// `update` for the record, or its `create` in the form for a new record. An action that
    /// names its own `.policy(..)` is allowed by it for a record being edited, and in the form
    /// for a new record only with [`Action::policy_for_new`] as well, which `create` and it
    /// must both allow. The form for a new record has no record yet, so the action's
    /// [`allowed`](Action::allowed), asked of a record, isn't asked there; those two are.
    #[must_use]
    pub fn suffix_action(self, action: Action<M, ()>) -> Self
    where
        M: Send + Sync + 'static,
    {
        self.affix(action, false)
    }

    /// A button at the start of the field's box that runs `action`; see
    /// [`suffix_action`](Self::suffix_action).
    #[must_use]
    pub fn prefix_action(self, action: Action<M, ()>) -> Self
    where
        M: Send + Sync + 'static,
    {
        self.affix(action, true)
    }

    fn affix(mut self, action: Action<M, ()>, prefix: bool) -> Self
    where
        M: Send + Sync + 'static,
    {
        let field = self.last().field.name;
        self.affixes.push(Affix {
            field,
            prefix,
            spec: action.into_spec(),
        });
        self
    }

    /// The action at `slug` of the field `field`.
    pub(crate) fn affix_of(&self, field: &str, slug: &str) -> Option<&Spec<M>> {
        self.affixes
            .iter()
            .find(|affix| affix.field == field && affix.spec.slug() == slug)
            .map(|affix| &affix.spec)
    }

    /// The buttons in fields' boxes.
    pub(crate) fn affixes(&self) -> &[Affix<M>] {
        &self.affixes
    }

    /// Stops the application when the definition can't be shown as written.
    pub(crate) fn checked(self) -> Self {
        let model = M::META.name;
        assert!(
            self.pending_section.is_none(),
            "Navis: the form of `{model}` starts a section and names no field after it",
        );
        for (at, affix) in self.affixes.iter().enumerate() {
            let label = &affix.spec.label;
            assert!(
                matches!(affix.spec.run, Run::Form(_)),
                "Navis: the action `{label}` on the field `{}` of `{model}`'s form runs with {}; a field's action runs with `.run_form(..)`",
                affix.field,
                affix.spec.run_kind()
            );
            let side = |prefix: bool| if prefix { "prefix" } else { "suffix" };
            assert!(
                !self.affixes[..at]
                    .iter()
                    .any(|other| other.field == affix.field && other.prefix == affix.prefix),
                "Navis: the field `{}` of `{model}`'s form has two {} actions; a box has room for one at each end",
                affix.field,
                side(affix.prefix)
            );
            let spec = self.fields.iter().find(|spec| spec.field.name == affix.field);
            let boxed = spec.is_some_and(|spec| {
                !spec.markdown
                    && spec.rows.is_none()
                    && matches!(
                        control(&spec.field),
                        Some("text" | "number" | "date" | "datetime-local" | "time")
                    )
            });
            assert!(
                boxed,
                "Navis: the field `{}` of `{model}`'s form has an action, but it isn't a box to type in, which has room for its button",
                affix.field
            );
        }
        self
    }

    /// Stops at start when an action's form, `of` naming the action and its resource, says what
    /// only a resource's form can do: a field's action, a block among its fields, where it opens,
    /// where it goes once saved, "Create & create another" or its pickers' buttons. An action's
    /// form draws its fields only, in the action's own dialog or page.
    pub(crate) fn check_action_form(&self, of: &str) {
        if let Some(affix) = self.affixes.first() {
            let side = if affix.prefix { "prefix_action" } else { "suffix_action" };
            panic!(
                "Navis: {of} gives the field `{}` of its form a `{side}`, which an action's form doesn't show; \
                 give the field's action to the resource's own form",
                affix.field
            );
        }
        let blocks = !self.blocks.is_empty() || self.fields.iter().any(|spec| !spec.blocks.is_empty());
        assert!(
            !blocks,
            "Navis: {of} puts a `.block(..)` among its form's fields, which an action's form doesn't show; \
             say it in the action's `.confirm(..)` question or a field's `.helper(..)`"
        );
        let resource_only = [
            (
                "`create_in`/`edit_in`/`open_in`",
                self.create_in != Place::Page || self.edit_in != Place::Page,
            ),
            (
                "`after_create`/`after_update`",
                self.after_create.is_some() || self.after_update.is_some(),
            ),
            ("`without_create_another`", !self.create_another),
            (
                "`creatable_pickers`/`editable_pickers`",
                self.creatable.is_some() || self.editable.is_some(),
            ),
        ];
        for (method, set) in resource_only {
            assert!(
                !set,
                "Navis: {of} sets {method} on its form, which only a resource's form has; an action's form opens \
                 where the action does and saves nothing; leave it out"
            );
        }
    }

    /// Each field takes the icons and colours of the values of the table's column of the same
    /// name.
    pub(crate) fn borrow_marks(mut self, columns: &[ColumnSpec<M>]) -> Self {
        for spec in &mut self.fields {
            if let Some(column) = columns.iter().find(|column| column.name == spec.field.name) {
                spec.marks = column.marks();
            }
        }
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

    /// What the form's fields need before the input struct reads what was sent.
    pub(crate) fn shapes(&self) -> Shapes {
        Shapes {
            moments: self.moments(),
            money: self.money_fields(),
            lists: self.list_shapes(),
            file_lists: self.file_lists(),
        }
    }

    /// What a record's page shows of the form, when the resource doesn't say: each field it
    /// draws, in its section and with its label and width, and the form's columns.
    pub(crate) fn entries(&self) -> (Option<Columns>, Vec<crate::record_view::EntrySpec>) {
        let entries =
            self.fields
                .iter()
                .filter_map(|spec| {
                    let control = control(&spec.field)?;
                    Some(crate::record_view::EntrySpec {
                        span: spec.span,
                        wide: spec.wide || matches!(control, "rows" | "pairs") || spec.markdown,
                        section: spec.section.clone().map(|(heading, description, columns)| {
                            crate::record_view::Section {
                                heading,
                                description,
                                columns,
                                ..crate::record_view::Section::default()
                            }
                        }),
                        ..crate::record_view::EntrySpec::named(spec.field.name, spec.label.clone())
                    })
                })
                .collect();
        (self.columns, entries)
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
    /// A select picked in a list with a search box; for an enum's values to tick, a select of
    /// several instead of boxes.
    pub searchable: bool,
    pub helper: Option<String>,
    pub placeholder: Option<String>,
    pub rows: Option<u8>,
    /// `full` for its section's whole width, else how many of its columns it takes: `1` to `4`.
    pub span: &'static str,
    /// Shown, but neither changed nor sent: [`Form::disabled`].
    pub disabled: bool,
    /// For a file field: the kinds of file offered, and the file stored now.
    pub accept: Option<String>,
    pub file: Option<upload::FileView>,
    /// For a field of several files: the files stored now.
    pub files: Vec<upload::FileView>,
    /// What stands before and after the box, such as a money field's `$`.
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    /// Actions on buttons at the box's start and end.
    pub prefix_action: Option<AffixView>,
    pub suffix_action: Option<AffixView>,
    /// A list's items or a map's entries, as JSON.
    pub items: serde_json::Value,
    /// Shown only while another field holds one of some values.
    pub when: Option<WhenView>,
    /// For a list of rows: the fields of a row.
    pub columns: Vec<ColumnView>,
    /// For the key of a belongs-to: how it picks the related record.
    pub picker: Option<PickerView>,
}

/// A run of fields under one heading; the fields before the first section have none.
#[derive(Debug, Serialize)]
pub(crate) struct SectionView {
    pub heading: Option<String>,
    pub description: Option<String>,
    /// How many columns its fields are laid out in, when the section or the form says; the
    /// panel's otherwise.
    pub columns: Option<u8>,
    pub fields: Vec<FieldView>,
    /// Blocks among its fields, each before the field at its index, or at its end.
    #[serde(skip)]
    pub blocks: Vec<(usize, crate::block::Block)>,
}

/// The form for `record`, or for a new record when there is none. Fields the form can't draw
/// yet (lists, nested structs) are left out.
pub(crate) fn view<M: Model>(
    form: &Form<M>,
    record: Option<&M>,
    names: &Names<'_>,
    zone: &TimeZone,
) -> Vec<SectionView> {
    starting(form, record, None, names, zone)
}

/// [`view`], each field starting from its value in `start`, what the resource's `create` or
/// `edit` gave, when it is there; from the record otherwise, or empty.
pub(crate) fn starting<M: Model>(
    form: &Form<M>,
    record: Option<&M>,
    start: Option<&serde_json::Map<String, serde_json::Value>>,
    names: &Names<'_>,
    zone: &TimeZone,
) -> Vec<SectionView> {
    let read = |spec: &FieldSpec| {
        if let Some(value) = start.and_then(|start| start.get(spec.field.name)) {
            return start_scalar(value, &spec.field.kind);
        }
        record.and_then(|record| column_value(record, spec.field.name))
    };
    drawn(form, record.is_some(), &read, names, zone)
}

/// The form for a new record filled from `source`, a record to copy: each field that is a
/// column of the model starts from the source's value, but those `except` names and file
/// fields, which a copy never shares; any other field from its value in `start`, what the
/// resource's `create` gave, or empty.
pub(crate) fn replica<M: Model>(
    form: &Form<M>,
    source: &M,
    except: &[&'static str],
    start: Option<&serde_json::Map<String, serde_json::Value>>,
    names: &Names<'_>,
    zone: &TimeZone,
) -> Vec<SectionView> {
    let read = |spec: &FieldSpec| {
        let name = spec.field.name;
        let copied = !except.contains(&name) && !is_file(&spec.field.kind);
        let column = M::META.columns.iter().any(|column| column.name == name);
        if copied && column {
            return column_value(source, name);
        }
        start
            .and_then(|start| start.get(name))
            .and_then(|value| start_scalar(value, &spec.field.kind))
    };
    drawn(form, false, &read, names, zone)
}

/// The value of `record`'s column `name`, when the model has such a column.
fn column_value<M: Model>(record: &M, name: &str) -> Option<Scalar> {
    let column = M::META.columns.iter().find(|column| column.name == name)?;
    cell::read((column.value)(record)).1
}

/// The form for a record, when `editing`, or for a new record, each field's value as `read`
/// gives it: the fields that form shows, some of them disabled.
fn drawn<M: Model>(
    form: &Form<M>,
    editing: bool,
    read: &dyn Fn(&FieldSpec) -> Option<Scalar>,
    names: &Names<'_>,
    zone: &TimeZone,
) -> Vec<SectionView> {
    let hidden = form.hidden_in(editing);
    let disabled = form.disabled_in(editing);
    sections_of(
        &form.fields,
        (&form.blocks, &hidden, &disabled),
        form.columns,
        read,
        names,
        zone,
    )
}

/// The sections of a form of `fields` but those `hidden`, those `disabled` shown so, with
/// `blocks` at its end, each field's value as `read` gives it.
fn sections_of(
    fields: &[FieldSpec],
    (blocks, hidden, disabled): (&[crate::block::Block], &[&'static str], &[&'static str]),
    columns: Option<Columns>,
    read: &dyn Fn(&FieldSpec) -> Option<Scalar>,
    names: &Names<'_>,
    zone: &TimeZone,
) -> Vec<SectionView> {
    let form_columns = columns.map(Columns::count);
    let mut sections = vec![SectionView {
        heading: None,
        description: None,
        columns: form_columns,
        fields: Vec::new(),
        blocks: Vec::new(),
    }];
    let place = |sections: &mut Vec<SectionView>, blocks: &[crate::block::Block]| {
        if let Some(section) = sections.last_mut() {
            let before = section.fields.len();
            section
                .blocks
                .extend(blocks.iter().map(|block| (before, block.clone())));
        }
    };
    for spec in fields {
        if let Some((heading, description, columns)) = &spec.section {
            let text = |text: &str| names.text(text);
            sections.push(SectionView {
                heading: Some(text(heading)),
                description: description.as_deref().map(text),
                columns: columns.map(Columns::count).or(form_columns),
                fields: Vec::new(),
                blocks: Vec::new(),
            });
        }
        place(&mut sections, &spec.blocks);
        if control(&spec.field).is_none() || hidden.contains(&spec.field.name) {
            continue;
        }
        if let Some(section) = sections.last_mut() {
            let mut view = field_view(spec, read(spec), names, zone);
            if disabled.contains(&spec.field.name) {
                // Nothing to fill in: it is never sent.
                view.disabled = true;
                view.required = false;
            }
            section.fields.push(view);
        }
    }
    place(&mut sections, blocks);
    sections.retain(|section| !section.fields.is_empty() || !section.blocks.is_empty());
    // A field shown while another holds a value starts from that field's value in the record.
    let values: std::collections::HashMap<&str, String> = sections
        .iter()
        .flat_map(|section| &section.fields)
        .map(|field| (field.name, field.value.clone()))
        .collect();
    let whens: std::collections::HashMap<&str, &(&'static str, Vec<String>)> = fields
        .iter()
        .filter_map(|spec| Some((spec.field.name, spec.when.as_ref()?)))
        .collect();
    for field in sections.iter_mut().flat_map(|section| section.fields.iter_mut()) {
        if let Some((other, shown)) = whens.get(field.name) {
            field.when = Some(WhenView {
                field: other,
                values: shown.clone(),
                current: values.get(other).cloned().unwrap_or_default(),
            });
        }
    }
    sections
}

fn field_view(spec: &FieldSpec, read: Option<Scalar>, names: &Names<'_>, zone: &TimeZone) -> FieldView {
    let field = &spec.field;
    let control = if spec.markdown {
        "markdown"
    } else if spec.money.is_some() {
        "money"
    } else if spec.rows.is_some() && field.kind == FieldKind::Text {
        "textarea"
    } else {
        control(field).unwrap_or("text")
    };
    let formats = Formats::new(names.lang);
    let affixes = spec
        .money
        .as_ref()
        .map(|money| formats.currency_affixes(money.currency.code()));
    let minor_money = spec.money.as_ref().filter(|money| money.minor);
    // A list or map, as the template walks it.
    let items = match (&read, &field.kind) {
        (Some(Scalar::Json(json)), FieldKind::List(_) | FieldKind::Map(_)) => json.clone(),
        (_, FieldKind::Map(_)) => serde_json::Value::Object(serde_json::Map::new()),
        (_, FieldKind::List(_)) => serde_json::Value::Array(Vec::new()),
        _ => serde_json::Value::Null,
    };
    let value = match read {
        // A password is never shown, whatever the field is drawn as.
        Some(_) if control == "password" || field.kind == FieldKind::Password => String::new(),
        Some(Scalar::Json(_)) => String::new(),
        // Money kept in its smallest unit is edited in whole units, with the language's decimal
        // separator: 1999 cents as 19.99, or 19,99.
        Some(Scalar::Integer(amount)) if let Some(money) = minor_money => minor_as_shown(amount, money, &formats),
        // Money kept in whole units is edited the same way: 19.99 as 19,99 in uk.
        Some(value @ (Scalar::Integer(_) | Scalar::Number(_) | Scalar::Text(_)))
            if let Some(money) = spec.money.as_ref().filter(|money| !money.minor) =>
        {
            whole_as_shown(&value.plain(), money, &formats)
        }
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
        // A list may be left empty; its own rules say otherwise.
        required: !field.optional && !matches!(control, "checkbox" | "tags" | "choices" | "rows" | "pairs" | "files"),
        step: (field.kind == FieldKind::Number).then_some("any"),
        options: match &field.kind {
            FieldKind::Choice(values) => choices(names, values, &spec.marks),
            FieldKind::List(item) => match &**item {
                FieldKind::Choice(values) => choices(names, values, &spec.marks),
                _ => Vec::new(),
            },
            _ => Vec::new(),
        },
        searchable: match &field.kind {
            FieldKind::Choice(values) => spec.searchable || values.len() > SEARCH_ABOVE,
            FieldKind::List(item) => match &**item {
                FieldKind::Choice(values) => spec.searchable || values.len() > TICK_UP_TO,
                _ => false,
            },
            _ => false,
        },
        items,
        when: None,
        columns: columns(field, names),
        picker: None,
        helper: spec.helper.as_deref().map(|text| names.text(text)),
        placeholder: spec.placeholder.as_deref().map(|text| names.text(text)),
        rows: spec.rows,
        // Rows and named values need the room.
        span: if spec.wide || matches!(control, "rows" | "pairs") {
            "full"
        } else {
            match spec.span {
                Some(Columns::Two) => "2",
                Some(Columns::Three) => "3",
                Some(Columns::Four) => "4",
                _ => "1",
            }
        },
        disabled: false,
        accept: (!spec.accept.is_empty())
            .then(|| spec.accept.iter().map(FileKind::accept).collect::<Vec<_>>().join(",")),
        file: None,
        files: Vec::new(),
        prefix: affixes
            .as_ref()
            .map(|(before, _)| before.clone())
            .filter(|text| !text.is_empty()),
        suffix: affixes.map(|(_, after)| after).filter(|text| !text.is_empty()),
        prefix_action: None,
        suffix_action: None,
    }
}

/// An enum's values to choose from, each in words, translated, with the icon and colour the
/// table's column gives it.
fn choices(names: &Names<'_>, values: &[&'static str], marks: &Marks) -> Vec<Choice> {
    values
        .iter()
        .map(|value| Choice {
            value: (*value).to_owned(),
            label: names.value(|| words(value)),
            icon: marks.icon(value),
            color: marks.color(value),
            edit: None,
        })
        .collect()
}

/// The fields of each row of a list of rows. A row field's label and values are the
/// application's messages `{resource}-{list}-{field}`, as in `bundles-parts-quantity`.
fn columns(field: &Field, names: &Names<'_>) -> Vec<ColumnView> {
    let FieldKind::List(item) = &field.kind else {
        return Vec::new();
    };
    let FieldKind::Group(fields) = &**item else {
        return Vec::new();
    };
    fields
        .iter()
        .map(|column| {
            let label = names.field(column.name, None);
            let control = control(column).unwrap_or("text");
            ColumnView {
                name: column.name,
                label,
                control,
                required: !column.optional && control != "checkbox",
                step: (column.kind == FieldKind::Number).then_some("any"),
                options: match &column.kind {
                    FieldKind::Choice(values) => choices(names, values, &Marks::default()),
                    _ => Vec::new(),
                },
                width: match control {
                    "checkbox" => "max-content",
                    "text" => "minmax(0, 2fr)",
                    _ => "minmax(0, 1fr)",
                },
            }
        })
        .collect()
}

/// An amount a field keeps in its currency's smallest unit as its box shows it: in whole units,
/// with the language's decimal separator, 1999 cents as `19.99`, or `19,99`.
pub(crate) fn minor_as_shown(amount: i128, money: &Money, formats: &Formats) -> String {
    let digits = formats.currency_digits(money.currency.code());
    in_whole_units(amount, digits).replace('.', &formats.decimal_separator().to_string())
}

/// An amount kept in whole units, as the record or an action holds it (`19.99`, `20`), as a money
/// field shows it: with the currency's decimals and the language's separator (`19,99`, `20,00`).
/// What isn't an amount of the currency is shown as it is.
pub(crate) fn whole_as_shown(amount: &str, money: &Money, formats: &Formats) -> String {
    let digits = formats.currency_digits(money.currency.code());
    in_smallest_units(amount, digits).map_or_else(
        || amount.to_owned(),
        |amount| minor_as_shown(i128::from(amount), money, formats),
    )
}

/// An amount kept in a currency's smallest unit, written in whole units with `digits` decimals:
/// `1999` with 2 is `19.99`, `-5` is `-0.05`, `500` with 0 is `500`.
pub(crate) fn in_whole_units(amount: i128, digits: u32) -> String {
    if digits == 0 {
        return amount.to_string();
    }
    let unit = 10_u128.pow(digits);
    let sign = if amount < 0 { "-" } else { "" };
    let amount = amount.unsigned_abs();
    format!(
        "{sign}{}.{:0width$}",
        amount / unit,
        amount % unit,
        width = digits as usize
    )
}

/// What the user typed as an amount, in the currency's smallest unit: `19.99`, `19,99` and
/// `1 234.5` are read with `digits` decimals as `1999`, `1999` and `123450`. `None` when it isn't
/// an amount, or has more decimals than the currency, so the input struct's rules say so.
pub(crate) fn in_smallest_units(typed: &str, digits: u32) -> Option<i64> {
    let compact: String = typed.chars().filter(|c| !c.is_whitespace() && *c != '\'').collect();
    // The last separator is the decimal one; any before it group thousands.
    let point = compact.rfind(['.', ',']);
    let (whole, fraction) = match point {
        Some(at) => (&compact[..at], &compact[at + 1..]),
        None => (compact.as_str(), ""),
    };
    let whole: String = whole.chars().filter(|c| *c != '.' && *c != ',').collect();
    let (negative, whole) = match whole.strip_prefix('-') {
        Some(rest) => (true, rest.to_owned()),
        None => (false, whole),
    };
    let digits_only = |text: &str| text.chars().all(|c| c.is_ascii_digit());
    if whole.is_empty() && fraction.is_empty()
        || !digits_only(&whole)
        || !digits_only(fraction)
        || fraction.len() > digits as usize
    {
        return None;
    }
    let unit = 10_i64.checked_pow(digits)?;
    let whole: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let fraction: i64 = if fraction.is_empty() {
        0
    } else {
        format!("{fraction:0<width$}", width = digits as usize).parse().ok()?
    };
    let amount = whole.checked_mul(unit)?.checked_add(fraction)?;
    Some(if negative { -amount } else { amount })
}

/// How a date with a time is written in a form: what `<input type="datetime-local">` sends.
pub(crate) const LOCAL: &str = "%Y-%m-%dT%H:%M";

/// The control a field is edited with.
/// The control a field is edited with, or `None` for one a form can't edit yet, such as a
/// struct inside the input struct.
fn control(field: &Field) -> Option<&'static str> {
    Some(match &field.kind {
        FieldKind::Boolean => "checkbox",
        FieldKind::Integer | FieldKind::Number => "number",
        FieldKind::Choice(_) => "select",
        FieldKind::File => "file",
        FieldKind::Date => "date",
        FieldKind::Time => "time",
        FieldKind::DateTime | FieldKind::Moment => "datetime-local",
        FieldKind::List(item) if **item == FieldKind::File => "files",
        FieldKind::List(_) | FieldKind::Map(_) => match list_shape(&field.kind)? {
            ListShape::Tags => "tags",
            ListShape::Choices => "choices",
            ListShape::Rows { .. } => "rows",
            ListShape::Pairs => "pairs",
        },
        FieldKind::Group(_) | FieldKind::Other => return None,
        FieldKind::Password => "password",
        FieldKind::Text if field.name.ends_with("password") => "password",
        FieldKind::Text => "text",
    })
}

/// A field of one file or of several.
fn is_file(kind: &FieldKind) -> bool {
    match kind {
        FieldKind::File => true,
        FieldKind::List(item) => **item == FieldKind::File,
        _ => false,
    }
}

/// How a list or map is edited, which also says how the panel tidies what it sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ListShape {
    /// Words or numbers added one by one: a `Vec<String>`.
    Tags,
    /// Some of an enum's values, ticked: a `Vec<Status>`.
    Choices,
    /// Rows of a struct's fields, such as a `Vec<Part>`; `booleans` are its yes-or-no fields.
    Rows { booleans: Vec<&'static str> },
    /// Values under names the user types: a `BTreeMap<String, String>`.
    Pairs,
}

/// How a field of this kind is edited as a list, when it is one a form can edit.
pub(crate) fn list_shape(kind: &FieldKind) -> Option<ListShape> {
    let plain = |kind: &FieldKind| matches!(kind, FieldKind::Text | FieldKind::Integer | FieldKind::Number);
    match kind {
        FieldKind::List(item) if plain(item) => Some(ListShape::Tags),
        FieldKind::List(item) if matches!(**item, FieldKind::Choice(_)) => Some(ListShape::Choices),
        FieldKind::List(item) => match &**item {
            // A row holds fields edited in one box each.
            FieldKind::Group(fields)
                if !fields.is_empty()
                    && fields.iter().all(|field| {
                        matches!(
                            field.kind,
                            FieldKind::Text
                                | FieldKind::Integer
                                | FieldKind::Number
                                | FieldKind::Boolean
                                | FieldKind::Choice(_)
                                | FieldKind::Date
                                | FieldKind::Time
                        )
                    }) =>
            {
                Some(ListShape::Rows {
                    booleans: fields
                        .iter()
                        .filter(|field| field.kind == FieldKind::Boolean)
                        .map(|field| field.name)
                        .collect(),
                })
            }
            _ => None,
        },
        FieldKind::Map(value) if plain(value) => Some(ListShape::Pairs),
        _ => None,
    }
}

/// What a form sent for a list or map, as its input struct reads it. A form sends a list as an
/// array or as an object keyed by position, and leaves out a list with nothing in it; it sends
/// named values as rows of a name and a value. Empty items, blank rows and rows without a name
/// are dropped, and a row's unticked boxes are `0`.
pub(crate) fn tidy_list(sent: Option<serde_json::Value>, shape: &ListShape) -> serde_json::Value {
    use serde_json::Value;

    let blank = |value: &Value| match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        _ => false,
    };
    let items: Vec<Value> = match sent {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => items,
        // Named values a client sends as they are.
        Some(Value::Object(map)) if *shape == ListShape::Pairs && !map.values().all(Value::is_object) => {
            return Value::Object(map);
        }
        Some(Value::Object(map)) => {
            let mut entries: Vec<(String, Value)> = map.into_iter().collect();
            entries.sort_by_key(|(key, _)| key.parse::<u64>().unwrap_or(u64::MAX));
            entries.into_iter().map(|(_, item)| item).collect()
        }
        Some(item) => vec![item],
    };
    match shape {
        ListShape::Tags | ListShape::Choices => Value::Array(items.into_iter().filter(|item| !blank(item)).collect()),
        ListShape::Rows { booleans } => Value::Array(
            items
                .into_iter()
                .filter_map(|row| {
                    let Value::Object(mut row) = row else { return None };
                    let typed = row
                        .iter()
                        .any(|(name, value)| !booleans.contains(&name.as_str()) && !blank(value));
                    if !typed {
                        return None;
                    }
                    for name in booleans {
                        row.entry(*name).or_insert_with(|| Value::from("0"));
                    }
                    Some(Value::Object(row))
                })
                .collect(),
        ),
        ListShape::Pairs => Value::Object(
            items
                .into_iter()
                .filter_map(|row| {
                    let key = row.get("key")?.as_str()?.trim().to_owned();
                    let value = row.get("value").cloned().unwrap_or(Value::from(""));
                    (!key.is_empty()).then_some((key, value))
                })
                .collect(),
        ),
    }
}

/// When a field is shown: while `field` holds one of `values`. `current` is that field's value
/// in the record, for a form that hasn't been sent back.
#[derive(Debug, Serialize)]
pub(crate) struct WhenView {
    pub field: &'static str,
    pub values: Vec<String>,
    pub current: String,
}

/// One field of a row in a list of rows, as the template draws it.
#[derive(Debug, Serialize)]
pub(crate) struct ColumnView {
    pub name: &'static str,
    pub label: String,
    pub control: &'static str,
    pub required: bool,
    pub step: Option<&'static str>,
    pub options: Vec<Choice>,
    /// Its share of the row: text the most, numbers and dates less, a box to tick its own size.
    pub width: &'static str,
}

#[cfg(test)]
mod tests {
    use super::{FileKind, in_smallest_units, in_whole_units};

    #[test]
    fn file_kinds_are_written_as_the_accept_attribute_reads_them() {
        assert_eq!(FileKind::Image.accept(), "image/*");
        assert_eq!(FileKind::Pdf.accept(), ".pdf,application/pdf");
        assert_eq!(FileKind::custom(" Application/X-Foo ").accept(), "application/x-foo");
        for written in ["application/x-foo", "model/*", "application/vnd.ms-excel", ".docx"] {
            assert!(FileKind::is_well_formed(written), "{written}");
        }
        for written in [
            "",
            ".",
            "pdf",
            "image/",
            "/x",
            "*/*x",
            "image/png,.pdf",
            ".do cx",
            "a/b\"\"",
        ] {
            assert!(!FileKind::is_well_formed(written), "{written}");
        }
    }

    #[test]
    fn what_a_form_sends_for_a_list_is_tidied() {
        use super::{ListShape, tidy_list};
        use serde_json::json;

        assert_eq!(tidy_list(None, &ListShape::Tags), json!([]));
        assert_eq!(
            tidy_list(Some(json!(["rope", " ", "", "knot"])), &ListShape::Tags),
            json!(["rope", "knot"])
        );
        assert_eq!(tidy_list(Some(json!("rope")), &ListShape::Tags), json!(["rope"]));
        assert_eq!(
            tidy_list(Some(json!({ "1": "b", "0": "a" })), &ListShape::Choices),
            json!(["a", "b"])
        );

        let rows = ListShape::Rows {
            booleans: vec!["spare"],
        };
        assert_eq!(
            tidy_list(
                Some(json!([
                    { "name": "Shackle", "quantity": "2", "spare": "1" },
                    { "name": "", "quantity": "" },
                    { "name": "Rope", "quantity": "" },
                ])),
                &rows
            ),
            json!([
                { "name": "Shackle", "quantity": "2", "spare": "1" },
                { "name": "Rope", "quantity": "", "spare": "0" },
            ])
        );

        assert_eq!(
            tidy_list(
                Some(json!([
                    { "key": "Colour", "value": "Red" },
                    { "key": " ", "value": "lost" },
                    { "key": "Length", "value": "10 m" },
                ])),
                &ListShape::Pairs
            ),
            json!({ "Colour": "Red", "Length": "10 m" })
        );
        assert_eq!(
            tidy_list(Some(json!({ "Colour": "Red" })), &ListShape::Pairs),
            json!({ "Colour": "Red" })
        );
        assert_eq!(tidy_list(None, &ListShape::Pairs), json!({}));
    }

    #[test]
    fn money_is_edited_in_whole_units() {
        assert_eq!(in_whole_units(1999, 2), "19.99");
        assert_eq!(in_whole_units(5, 2), "0.05");
        assert_eq!(in_whole_units(-5, 2), "-0.05");
        assert_eq!(in_whole_units(500, 0), "500");
        assert_eq!(in_whole_units(1234, 3), "1.234");
    }

    #[test]
    fn typed_amounts_are_read_in_the_smallest_unit() {
        assert_eq!(in_smallest_units("19.99", 2), Some(1999));
        assert_eq!(in_smallest_units("19,99", 2), Some(1999));
        assert_eq!(in_smallest_units("19.9", 2), Some(1990));
        assert_eq!(in_smallest_units("19", 2), Some(1900));
        assert_eq!(in_smallest_units(".5", 2), Some(50));
        assert_eq!(in_smallest_units("1 234,50", 2), Some(123_450));
        assert_eq!(in_smallest_units("1,234.50", 2), Some(123_450));
        assert_eq!(in_smallest_units("1\u{a0}234", 2), Some(123_400));
        assert_eq!(in_smallest_units("-3.10", 2), Some(-310));
        assert_eq!(in_smallest_units("500", 0), Some(500));
        assert_eq!(
            in_smallest_units("19.999", 2),
            None,
            "more decimals than the currency has"
        );
        assert_eq!(in_smallest_units("5.5", 0), None);
        assert_eq!(in_smallest_units("abc", 2), None);
        assert_eq!(in_smallest_units("", 2), None);
        assert_eq!(in_smallest_units("-", 2), None);
    }
}

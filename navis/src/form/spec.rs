//! What a form holds for each field, picker and affix action, and the form of an application's
//! page.

use std::borrow::Cow;

use super::*;

/// How one field of a form is shown.
pub(crate) struct FieldSpec {
    pub(super) field: Field,
    /// Blocks the form put just before this field.
    pub(super) blocks: Vec<crate::block::Block>,
    pub(crate) label: Option<String>,
    pub(crate) helper: Option<String>,
    pub(crate) placeholder: Option<String>,
    /// How it is edited, when not as the type of its value says: `.kind(..)`, `.money(..)`,
    /// `.textarea()`.
    pub(crate) kind: Option<crate::kind::Fills>,
    /// Takes the form's whole width.
    pub(crate) wide: bool,
    /// Takes this many of its section's columns.
    pub(crate) span: Option<Columns>,
    /// A section that starts with this field.
    pub(super) section: Option<Section>,
    /// The step, tab and fieldset that start with this field.
    pub(super) parts: Parts,
    /// Its place among the fields the form names, once the form names it.
    pub(super) named: Option<usize>,
    /// For a file field: the disk and directory its files go to (the resource's address by
    /// default), and the kinds of file the browser offers.
    pub(super) disk: String,
    pub(super) directory: Option<String>,
    pub(super) accept: Vec<FileKind>,
    /// Shown only while another field holds one of these values, as the form sends them.
    pub(super) when: Option<(&'static str, Vec<String>)>,
    /// Offers what fits another field's value.
    pub(super) depends: Option<Depends>,
    /// A select with search whatever the number of its values.
    pub(super) searchable: bool,
    /// Its values laid out to pick from, in place of the control its type takes.
    pub(super) layout: Option<ChoiceLayout>,
    /// What its box of text offers as the user types.
    pub(crate) suggestions: Vec<String>,
    /// What adds a word to its list, when the form says; a comma otherwise.
    pub(super) split_keys: Option<Vec<super::SplitKey>>,
    /// The cursor starts in it when the form opens.
    pub(super) autofocus: bool,
    /// The icons and colours of its values, borrowed from the table's column of the same name.
    pub(super) marks: Marks,
    /// For a belongs-to's key: which of the related records it offers.
    pub(super) options: Option<Narrowing>,
    /// For a belongs-to's key: what each related record it offers is called.
    pub(super) record_title: Option<Titling>,
    /// For a belongs-to's key: whether a new related record may be created from it, and whether
    /// the picked one may be changed, when the field says; the form's or the panel's otherwise.
    pub(super) creatable: Option<bool>,
    pub(super) editable: Option<bool>,
    /// Which of the resource's forms show it, and which show it without sending it, when the
    /// form says.
    pub(super) per_form: Option<PerForm>,
    /// Who gets the field; for anyone else the form doesn't have it.
    pub(super) rules: Rules,
    /// For a morph-to's key: the field of what its record is, drawn with this one.
    pub(super) kind_field: Option<MorphField>,
    /// For what a morph-to's record is: the field of its key, which draws this one.
    pub(super) drawn_by: Option<&'static str>,
    /// For a has-many in `rows(..)`: what each of its rows shows.
    pub(super) row: Option<Arc<dyn RowFields>>,
}

/// The field of what a morph-to's record is, as the field of its key keeps it.
#[derive(Clone, Copy)]
pub(crate) struct MorphField {
    pub name: &'static str,
    /// Whether a morph name is one of those the relation leads to.
    pub parses: fn(&str) -> bool,
}

/// What a field of a morph-to sends as its kind when it holds a record the user doesn't see: the
/// record stays as it is, and the page never says which it is.
pub(crate) const KEPT: &str = "_kept";

/// What a form says of the kind each morph-to's picker was drawn for: `_kind[commentable_id]`. A
/// record picked among one kind's is none of another's, though their keys are equal.
pub(crate) const PICKED_KIND: &str = "_kind";

/// The fields of a form that `.allowed(..)` keeps from one user, by name: neither drawn nor read
/// from what is sent.
#[derive(Debug, Default)]
pub(crate) struct WithheldFields {
    pub(super) names: Vec<&'static str>,
    /// How many of the first of them have a rule that says so; the rest wait for one of them
    /// ([`Form::visible_when`], [`Form::options_for`], [`Form::choices_for`]), so whether they show,
    /// or what they offer, would tell its value.
    pub(super) ruled: usize,
}

impl WithheldFields {
    pub(crate) fn names(&self) -> &[&'static str] {
        &self.names
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.names.contains(&name)
    }

    /// Whether the field is kept back only because the field it waits for is.
    pub(crate) fn waits(&self, name: &str) -> bool {
        self.names[self.ruled..].contains(&name)
    }

    /// The same, and the fields `names` too.
    pub(crate) fn and(mut self, names: impl IntoIterator<Item = &'static str>) -> Self {
        self.names.extend(names);
        self
    }
}

/// How a field's choices are laid out on the form, all in sight: [`Form::radio`],
/// [`Form::buttons`] or [`Form::checkboxes`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChoiceLayout {
    Radio,
    Buttons,
    Checkboxes,
}

impl ChoiceLayout {
    /// The method that asks for it, which is also the control the form's template knows one
    /// choice by.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::Radio => "radio",
            Self::Buttons => "buttons",
            Self::Checkboxes => "checkboxes",
        }
    }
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
pub(crate) struct Narrowing(pub(super) Arc<dyn Any + Send + Sync>);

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
pub(crate) struct Titling(pub(super) Arc<dyn Any + Send + Sync>);

/// A related record's title.
pub(crate) type TitleOf<N> = Arc<dyn Fn(&N) -> String + Send + Sync>;

impl Titling {
    /// The title of `record`: none when it was written for another model.
    pub(crate) fn of<N: Model>(&self, record: &N) -> Option<String> {
        self.0.downcast_ref::<TitleOf<N>>().map(|title| title(record))
    }
}

/// Whose records a field picks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PickedFrom {
    /// One model's, by its type.
    Model(std::any::TypeId),
    /// Those of the model a morph-to names so; nobody's while no kind is chosen.
    Kind(Option<String>),
}

/// A field that picks one of a related model's records: the model, which of its
/// records the field offers, and the related column its value is, the key by default.
#[derive(Clone)]
pub(crate) struct Picker {
    pub related: PickedFrom,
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

impl Picker {
    /// The resource whose records it picks.
    pub(crate) fn resource<'a>(
        &self,
        resources: &'a std::collections::BTreeMap<String, Arc<dyn crate::resource::AnyResource>>,
    ) -> Option<&'a Arc<dyn crate::resource::AnyResource>> {
        match &self.related {
            PickedFrom::Model(model) => crate::resource::of_model(resources, *model),
            PickedFrom::Kind(kind) => crate::resource::of_morph(resources, kind.as_deref()?),
        }
        .ok()
        .flatten()
    }

    /// Whether it picks what a morph-to leads to.
    pub(crate) const fn is_morph(&self) -> bool {
        matches!(self.related, PickedFrom::Kind(_))
    }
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
pub(super) const TICK_UP_TO: usize = 7;

/// What a form's fields need before the input struct reads what was sent: each field read by
/// its kind (moments on the panel's clock, money typed people's way), lists and maps tidied,
/// fields of several files.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shapes {
    pub kinds: Vec<(&'static str, crate::kind::Fills)>,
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

impl Money {
    /// `amount`, a value as the field keeps it, as its box shows it; what is no amount as it is.
    pub(crate) fn as_shown(&self, amount: &str, formats: &Formats) -> String {
        match amount.parse() {
            Ok(amount) if self.minor => minor_as_shown(amount, self.currency, formats),
            Err(_) if self.minor => amount.to_owned(),
            _ => whole_as_shown(amount, self.currency, formats),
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

/// Each field and the kind it is read by, as the input struct reads what was sent.
pub(crate) fn kinds(fields: &[FieldSpec]) -> Vec<(&'static str, crate::kind::Fills)> {
    fields
        .iter()
        .filter_map(|spec| Some((spec.field.name, spec.fills()?)))
        .collect()
}

impl FieldSpec {
    /// Whether it is a password: the framework's `Password`, text whose name ends in `password`,
    /// or a field shown as one with `.kind(PasswordKind)`. Its box never shows what is kept.
    pub(crate) fn is_password(&self) -> bool {
        control(&self.field) == Some("password") || self.kind.as_ref().is_some_and(|kind| kind.password)
    }

    /// The kind it is edited by: its own, or the one the type of its value takes; none for a
    /// field the form draws in its own way, such as files and lists.
    pub(crate) fn fills(&self) -> Option<crate::kind::Fills> {
        self.kind
            .clone()
            .or_else(|| crate::kind::by_type(self.field.name, &self.field.kind))
    }

    /// Edited as `kind` says; markdown takes the form's whole width.
    ///
    /// # Panics
    ///
    /// When the field is one the form draws in its own way: a file, a list, a map.
    #[track_caller]
    pub(crate) fn set_kind(&mut self, kind: crate::kind::Fills, form: &str) {
        assert!(
            crate::kind::by_type(self.field.name, &self.field.kind).is_some(),
            "Navis: the form of `{form}` gives `{}` a kind, but the form draws a file, a list or a map in its own way",
            self.field.name
        );
        self.wide |= kind.markdown;
        self.kind = Some(kind);
    }

    /// Lays its choices out as `layout` says, in place of a select with search.
    pub(crate) fn lay_out(&mut self, layout: ChoiceLayout) {
        self.layout = Some(layout);
        self.searchable = false;
    }

    /// Stops when its choices can't be laid out or its box takes no suggestions: an enum and a
    /// kind's fixed choices carry no mark of their own in a field's type.
    fn check_control(&self, form: &str) {
        if self.layout.is_none() && self.suggestions.is_empty() {
            return;
        }
        let name = self.field.name;
        let drawn = self.fills().map(|kind| kind.name());
        match self.layout {
            Some(ChoiceLayout::Checkboxes) => assert!(
                list_shape(&self.field.kind) == Some(ListShape::Choices),
                "Navis: {form} ticks the values of `{name}` in `.checkboxes()`, which isn't a list of an enum's values"
            ),
            Some(layout) => assert!(
                drawn == Some("select"),
                "Navis: {form} shows `{name}` with `.{}()`, which has no fixed choices: it takes an enum's value, or a field kind that draws `Control::select(..)`",
                layout.name()
            ),
            None => {}
        }
        assert!(
            self.suggestions.is_empty() || matches!(drawn, Some("text" | "email" | "url" | "tel")),
            "Navis: {form} gives `{name}` suggestions, which only a box of one line of text shows"
        );
    }

    /// Its money, when its kind is money.
    pub(crate) fn money(&self) -> Option<Money> {
        let (currency, minor) = self.kind.as_ref()?.money?;
        Some(Money {
            field: self.field.name,
            currency,
            minor,
        })
    }

    /// A field shown as its kind asks, under `label` or its name in words.
    pub(super) fn of(field: Field, label: Option<String>) -> Self {
        FieldSpec {
            label,
            field,
            helper: None,
            placeholder: None,
            kind: None,
            wide: false,
            span: None,
            section: None,
            parts: Parts::default(),
            named: None,
            blocks: Vec::new(),
            disk: "public".into(),
            directory: None,
            accept: Vec::new(),
            when: None,
            depends: None,
            searchable: false,
            layout: None,
            suggestions: Vec::new(),
            split_keys: None,
            autofocus: false,
            marks: Marks::default(),
            options: None,
            record_title: None,
            creatable: None,
            editable: None,
            per_form: None,
            rules: Rules::default(),
            kind_field: None,
            drawn_by: None,
            row: None,
        }
    }

    /// The control it is edited with, as [`control`] says; rows of a has-many have their own.
    pub(super) fn control(&self) -> Option<&'static str> {
        if self.row.is_some() {
            return Some("rows");
        }
        control(&self.field)
    }
}

/// A page's form that sets the page's address.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Filtering {
    /// Whether something else than the defaults is chosen.
    pub chosen: bool,
}

/// A form of a page of the application's own: the fields of its input struct, the values it
/// starts from, its columns and its button.
pub(crate) struct PageForm {
    pub fields: Vec<FieldSpec>,
    pub values: serde_json::Map<String, serde_json::Value>,
    /// Its columns, and a section announced, waiting for the field named next.
    pub sections: Sections,
    pub submit: Option<String>,
    /// The handler that takes what it sends.
    pub run: Option<crate::page::Run>,
    /// Its input struct's check alone, for a Precognition request.
    pub check: Option<FieldsCheck>,
    /// Whether its fields are checked as they are filled in, when the form says.
    pub precognitive: Option<bool>,
    /// What the form is known by among the page's forms: its handler's name.
    pub key: Option<String>,
    /// Whether it filters its page instead of running a handler.
    pub filters: Option<Filtering>,
    /// The field being described: the last one named.
    current: Option<usize>,
    /// Its input struct's name, for what stops it.
    pub(crate) input: &'static str,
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
            sections: Sections::default(),
            submit: None,
            run: None,
            check: None,
            precognitive: None,
            key: None,
            filters: None,
            current: None,
            input: std::any::type_name::<T>().rsplit("::").next().unwrap_or_default(),
        }
    }

    /// Whether one of its fields has this name.
    pub(crate) fn has_field(&self, name: &str) -> bool {
        self.fields.iter().any(|spec| spec.field.name == name)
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
        name_in_turn(&mut self.fields, at);
        if let Some(section) = self.sections.take() {
            self.fields[at].section = Some(section);
        }
        if let Some(parts) = self.sections.take_parts() {
            self.fields[at].parts = parts;
        }
        self.current = Some(at);
    }

    /// The field being described: the last one named. The cursor keeps every field's option
    /// after a field, so one is always named here.
    pub(crate) fn last(&mut self) -> &mut FieldSpec {
        let at = self
            .current
            .unwrap_or_else(|| panic!("Navis: a page's form sets a field option before naming a field"));
        &mut self.fields[at]
    }

    /// Stops when a field spans more columns than the form has, `panel` being the panel's.
    pub(crate) fn check_columns(&self, panel: u8) {
        let form = format!("the page's form of `{}`", self.input);
        check_spans(&self.fields, self.sections.columns.map_or(panel, Columns::count), &form);
    }

    /// Stops when a field's control can't be drawn as the form asks.
    pub(crate) fn check_controls(&self) {
        check_controls(&self.fields, &format!("the page's form of `{}`", self.input));
        if self.filters.is_some() {
            self.check_filters();
        }
    }

    /// Stops when a filter can't stand in the page's address as its box gives it: the address is
    /// read by the framework alone, before the panel knows the form.
    fn check_filters(&self) {
        for spec in &self.fields {
            let (name, input) = (spec.field.name, self.input);
            let money = spec.fills().is_some_and(|kind| kind.money.is_some());
            let wrong = match control(&spec.field) {
                Some("file" | "files") => "a file",
                Some("password") => "a password",
                _ if spec.field.kind == ValueShape::Moment => {
                    "a moment, which the address would hold in UTC; take a `Date`"
                }
                _ if money => "an amount of money as people write it; take a number",
                _ => continue,
            };
            panic!("Navis: the filter `{name}` of `{input}` can't stand in the page's address: it is {wrong}");
        }
    }

    /// The cursor starts in the field being described.
    #[track_caller]
    pub(crate) fn autofocus(&mut self) {
        self.last().autofocus = true;
        check_autofocus(&self.fields, &format!("the page's form of `{}`", self.input));
    }

    /// Its sections, as the panel's forms draw them.
    pub(crate) fn view(&self, names: &Names<'_>, zone: &TimeZone) -> Vec<SectionView> {
        let read = |spec: &FieldSpec| self.values.get(spec.field.name).and_then(json_scalar);
        sections_of(
            (&self.fields, &[]),
            (&[], &[], &[]),
            self.sections.columns,
            &read,
            names,
            zone,
        )
    }
}

/// Gives the field at `at` its place among the fields named, the next one, unless it has one.
pub(super) fn name_in_turn(fields: &mut [FieldSpec], at: usize) {
    if fields[at].named.is_none() {
        let named = fields.iter().filter(|spec| spec.named.is_some()).count();
        fields[at].named = Some(named);
    }
}

/// `fields`, in the input struct's order, as a form draws them: those it names in the order it
/// names them, each followed by the fields it doesn't name that come after it in the struct;
/// the fields before the first one named stay first.
pub(super) fn in_named_order(fields: &[FieldSpec]) -> Vec<&FieldSpec> {
    let mut runs: Vec<(Option<usize>, Vec<&FieldSpec>)> = vec![(None, Vec::new())];
    for spec in fields {
        if spec.named.is_some() {
            runs.push((spec.named, Vec::new()));
        }
        if let Some((_, run)) = runs.last_mut() {
            run.push(spec);
        }
    }
    // Stable, and `None` first: the fields before the first one named keep their place.
    runs.sort_by_key(|(named, _)| *named);
    runs.into_iter().flat_map(|(_, run)| run).collect()
}

/// Each field's name and its label in the reader's language, as the form shows it; a field of
/// a has-many's rows is `lines.*.quantity`.
pub(crate) fn labels_of(fields: &[FieldSpec], names: &Names<'_>) -> Vec<(Cow<'static, str>, Label)> {
    let own = fields.iter().map(|spec| {
        let label = Label {
            text: names.field(spec.field.name, spec.label.as_deref()),
            money: spec.money(),
        };
        (Cow::Borrowed(spec.field.name), label)
    });
    let rows = fields
        .iter()
        .filter_map(|spec| Some((spec.field.name, spec.row.as_ref()?)));
    let of_rows = rows.flat_map(|(list, row)| {
        let columns = row.columns(names, &TimeZone::UTC).into_iter();
        columns.map(move |column| {
            let label = Label {
                text: column.label,
                money: column.money,
            };
            (Cow::Owned(format!("{list}.*.{}", column.name)), label)
        })
    });
    own.chain(of_rows).collect()
}

/// Those of `errors` about what is `asked` about: a field, or what is inside one.
pub(crate) fn only_of(
    errors: &laravel::validation::InvalidInput,
    asked: &[String],
) -> laravel::validation::InvalidInput {
    let about = |key: &str, name: &str| {
        key.strip_prefix(name)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    let mut kept = laravel::validation::InvalidInput::new();
    for (key, messages) in errors.errors() {
        if !asked.iter().any(|name| about(key, name)) {
            continue;
        }
        for message in messages {
            kept.add(key.clone(), message.clone());
        }
    }
    kept
}

/// What the fields' kinds couldn't read, `kinds`, said as a save says it, and the input struct's
/// errors, `read`, of the other fields.
pub(crate) fn with_kinds(
    kinds: Option<laravel::validation::InvalidInput>,
    read: Option<laravel::validation::InvalidInput>,
) -> laravel::validation::InvalidInput {
    let mut errors = kinds.unwrap_or_default();
    for (field, messages) in read.unwrap_or_default().errors() {
        if !errors.errors().contains_key(field) {
            for message in messages {
                errors.add(field.clone(), message.clone());
            }
        }
    }
    errors
}

/// Stops when a field's control can't be drawn as `form` asks.
pub(super) fn check_controls(fields: &[FieldSpec], form: &str) {
    for spec in fields {
        spec.check_control(form);
    }
}

/// Stops when the cursor would start in two fields of `form`.
#[track_caller]
pub(super) fn check_autofocus(fields: &[FieldSpec], form: &str) {
    let mut asked = fields.iter().filter(|spec| spec.autofocus).map(|spec| spec.field.name);
    if let (Some(first), Some(second)) = (asked.next(), asked.next()) {
        panic!("Navis: {form} starts the cursor in both `{first}` and `{second}`; keep `.autofocus()` on one field");
    }
}

/// Stops when a field of `fields` spans more columns than its section has; `columns` is the
/// form's, for a section that sets none, and `form` names the form.
pub(super) fn check_spans(fields: &[FieldSpec], columns: u8, form: &str) {
    let mut section: Option<&Section> = None;
    for spec in fields {
        if spec.section.is_some() {
            section = spec.section.as_ref();
        }
        let Some(span) = spec.span else { continue };
        let columns = section
            .and_then(|section| section.columns)
            .map_or(columns, Columns::count);
        let place = section.map_or_else(
            || "the form".to_owned(),
            |section| format!("its section “{}”", section.heading),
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
pub(super) fn start_scalar(value: &serde_json::Value, kind: &ValueShape) -> Option<CellValue> {
    let scalar = json_scalar(value)?;
    let CellValue::Text(text) = &scalar else {
        return Some(scalar);
    };
    let read = match kind {
        ValueShape::Date => text.parse().ok().map(CellValue::Date),
        ValueShape::Time => text.parse().ok().map(CellValue::Time),
        ValueShape::DateTime => text.parse().ok().map(CellValue::DateTime),
        ValueShape::Moment => text.parse().ok().map(CellValue::Moment),
        _ => None,
    };
    Some(read.unwrap_or(scalar))
}

/// A value of the JSON a page fills its form from, as a record's column would hold it.
fn json_scalar(value: &serde_json::Value) -> Option<CellValue> {
    Some(match value {
        serde_json::Value::Null => return None,
        serde_json::Value::Bool(flag) => CellValue::Boolean(*flag),
        serde_json::Value::Number(number) => match number.as_i64() {
            Some(whole) => CellValue::Integer(whole.into()),
            None => CellValue::Number(number.as_f64()?),
        },
        serde_json::Value::String(text) => CellValue::Text(text.clone()),
        other => CellValue::Json(other.clone()),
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
    /// Why the user may not run it: its button shows disabled, and says so.
    pub refused: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::{ChoiceLayout, PageForm};
    use laravel::Enum;
    use serde::{Deserialize, Serialize};

    #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
    enum Rig {
        Sloop,
        Ketch,
    }

    #[laravel::input]
    struct Trip {
        rig: Option<Rig>,
        rigs: Vec<Rig>,
        harbour: String,
        words: Vec<String>,
        notes: String,
        windy: bool,
    }

    /// A form whose field `name` is changed by `change`, its controls checked.
    fn checked(name: &str, change: impl Fn(&mut PageForm)) {
        let mut form = PageForm::of::<Trip>();
        form.select(name, "Trip");
        change(&mut form);
        form.check_controls();
    }

    #[test]
    fn choices_are_laid_out_and_text_takes_suggestions() {
        checked("rig", |form| form.last().lay_out(ChoiceLayout::Radio));
        checked("rig", |form| form.last().lay_out(ChoiceLayout::Buttons));
        checked("rigs", |form| form.last().lay_out(ChoiceLayout::Checkboxes));
        checked("harbour", |form| form.last().suggestions = vec!["Odesa".to_owned()]);
    }

    #[test]
    #[should_panic(
        expected = "Navis: the page's form of `Trip` shows `harbour` with `.radio()`, which has no fixed choices"
    )]
    fn radio_buttons_need_choices() {
        checked("harbour", |form| form.last().lay_out(ChoiceLayout::Radio));
    }

    #[test]
    #[should_panic(expected = "shows `windy` with `.buttons()`, which has no fixed choices")]
    fn a_yes_or_no_is_a_switch() {
        checked("windy", |form| form.last().lay_out(ChoiceLayout::Buttons));
    }

    #[test]
    #[should_panic(expected = "ticks the values of `words` in `.checkboxes()`, which isn't a list of an enum's values")]
    fn checkboxes_need_an_enums_values() {
        checked("words", |form| form.last().lay_out(ChoiceLayout::Checkboxes));
    }

    #[test]
    #[should_panic(expected = "gives `notes` suggestions, which only a box of one line of text shows")]
    fn a_box_of_several_lines_takes_no_suggestions() {
        checked("notes", |form| {
            let notes = form.last();
            notes.suggestions = vec!["Calm".to_owned()];
            notes.kind = Some(crate::kind::Fills::new::<_, String>(crate::kind::TextareaKind::new(4)));
        });
    }

    #[test]
    #[should_panic(expected = "starts the cursor in both `rig` and `harbour`; keep `.autofocus()` on one field")]
    fn the_cursor_starts_in_one_field() {
        checked("rig", |form| {
            form.autofocus();
            form.select("harbour", "Trip");
            form.autofocus();
        });
    }
}

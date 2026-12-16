//! A form as the template draws it: its sections and fields, with their values.

use std::fmt::Debug;

use laravel::db::Value;
use laravel::numeric::Decimal;

use super::*;
use crate::encrypted;

/// One field, as the form template draws it.
#[derive(Debug, Serialize)]
pub(crate) struct FieldView {
    pub name: &'static str,
    pub id: String,
    pub label: String,
    /// `text`, `textarea`, `number`, `date`, `password`, `checkbox`, `select`, the same choices
    /// as `radio` or `buttons`, a browser's
    /// own box such as `color`, or a control drawn in its own way, such as `files`.
    pub control: &'static str,
    /// What a control of a kind's own is drawn from.
    pub view: Option<serde_json::Map<String, serde_json::Value>>,
    /// The record's value; empty for a new record and always for a password.
    pub value: String,
    pub required: bool,
    /// A number's step: `any` for fractions.
    pub step: Option<String>,
    /// A number's or a slider's smallest and largest value.
    pub min: Option<String>,
    pub max: Option<String>,
    /// An amount typed as people write it: the keys for decimals, nothing offered from before.
    pub decimal_keys: bool,
    /// How it keeps its amount, when it is money: the messages about it speak of amounts.
    #[serde(skip)]
    pub money: Option<Money>,
    pub options: Vec<Choice>,
    /// A select picked in a list with a search box; for an enum's values to tick, a select of
    /// several instead of boxes.
    pub searchable: bool,
    /// What a box of text offers as the user types; any other text may be typed.
    pub suggestions: Vec<String>,
    /// The cursor starts in it when the form opens.
    pub autofocus: bool,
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
    /// Offers what fits another field's value.
    pub waits: Option<WaitView>,
    /// For a list of rows: the fields of a row.
    pub columns: Vec<ColumnView>,
    /// For the rows of a has-many: what each is, and what the user may do with them.
    pub owned: Option<RowsView>,
    /// For the key of a belongs-to: how it picks the related record.
    pub picker: Option<PickerView>,
    /// For a morph-to: the field of what its record is, drawn with this one.
    pub kind: Option<Box<FieldView>>,
}

/// A run of fields in one grid: under a section's heading, in a fieldset, or neither, such as
/// the fields before the first section. A run may start a step or a tab too; the fields after
/// it are in that step or tab until the next one starts.
#[derive(Debug, Serialize)]
pub(crate) struct SectionView {
    /// The step this run starts.
    pub step: Option<PartView>,
    /// The tab this run starts.
    pub tab: Option<PartView>,
    /// The section's heading, when the run starts a section.
    pub heading: Option<String>,
    pub description: Option<String>,
    pub collapsible: bool,
    pub collapsed: bool,
    pub aside: bool,
    /// The fieldset's legend, when the run is a fieldset: in the section before it, or in the
    /// form's grid when no section is started.
    pub legend: Option<String>,
    /// How many columns its fields are laid out in, when the section or the form says; the
    /// panel's otherwise.
    pub columns: Option<u8>,
    pub fields: Vec<FieldView>,
    /// Blocks among its fields, each before the field at its index, or at its end.
    #[serde(skip)]
    pub blocks: Vec<(usize, crate::block::Block)>,
}

/// A tab or a step, as the form template draws it.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PartView {
    pub label: String,
    pub icon: Option<Icon>,
    pub description: Option<String>,
}

impl PartView {
    pub(crate) fn of(part: &Part, names: &Names<'_>) -> Self {
        Self {
            label: names.text(&part.label),
            icon: part.icon,
            description: part.description.as_deref().map(|text| names.text(text)),
        }
    }
}

/// The form for `record` as someone who only looks at it sees it: an encrypted value is there,
/// but hidden. Fields the form can't draw yet (lists, nested structs) are left out.
pub(crate) fn view<M: Model + Debug>(
    form: &FormSpec<M>,
    withheld: &WithheldFields,
    record: Option<&M>,
    names: &Names<'_>,
    zone: &TimeZone,
) -> Vec<SectionView> {
    let hidden = record.map(|record| encrypted::each(record, &encrypted::HIDDEN.into()));
    starting(form, withheld, record, hidden.as_ref(), names, zone)
}

/// The form to fill in, for `record`, which the user may change, or for a new record when there
/// is none: each field starts from its value in `start`, what the resource's `create` or `edit`
/// gave, when it is there; from the record otherwise, an encrypted value in plain text, or empty.
/// The fields `withheld` from the user aren't in it.
pub(crate) fn starting<M: Model + Debug>(
    form: &FormSpec<M>,
    withheld: &WithheldFields,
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
    drawn(form, (record.is_some(), withheld), &read, names, zone)
}

/// The form for a new record filled from `source`, a record to copy: each field that is a
/// column of the model starts from the source's value, but those `except` names and file
/// fields, which a copy never shares; any other field from its value in `start`, what the
/// resource's `create` gave, or empty.
pub(crate) fn replica<M: Model + Debug>(
    form: &FormSpec<M>,
    withheld: &WithheldFields,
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
    drawn(form, (false, withheld), &read, names, zone)
}

/// The value of `record`'s column `name` as a form edits it, when the model has such a column.
pub(super) fn column_value<M: Model + Debug>(record: &M, name: &str) -> Option<CellValue> {
    let column = M::META.columns.iter().find(|column| column.name == name)?;
    match encrypted::plain(record, column) {
        // More digits than a float keeps: edited as written, or saving it would round it.
        Value::Decimal(Some(decimal)) if !fits_a_float(&decimal) => Some(CellValue::Text(decimal.to_string())),
        value => cell::read(value).1,
    }
}

/// The times of `record` that `form` edits, each as its box shows it and as the record keeps it.
pub(crate) fn exact_times<M: Model + Debug>(
    form: &FormSpec<M>,
    record: &M,
    names: &Names<'_>,
    zone: &TimeZone,
) -> Vec<ExactTime> {
    let formats = Formats::new(names.lang);
    let exact = |spec: &FieldSpec| {
        let field = spec.field.name;
        let value = column_value(record, field)?;
        let exact = match (&spec.field.kind, &value) {
            (ValueShape::Moment, CellValue::Moment(moment)) => moment.to_string(),
            (ValueShape::DateTime, value) => value.as_date_time(zone)?.to_string(),
            (ValueShape::Time, CellValue::Time(time)) => time.to_string(),
            _ => return None,
        };
        let cx = FieldContext {
            name: field,
            lang: names.lang,
            i18n: names.i18n,
            formats: &formats,
            zone,
            now: laravel::time::Timestamp::now(),
        };
        let shown = spec.fills()?.fill(&value, &cx);
        Some(ExactTime { field, shown, exact })
    };
    form.fields.iter().filter_map(exact).collect()
}

/// Whether `decimal` is the same number after it was read as a float.
fn fits_a_float(decimal: &Decimal) -> bool {
    let float = decimal.to_string().parse::<f64>();
    float.is_ok_and(|float| float.to_string().parse::<Decimal>().is_ok_and(|read| read == *decimal))
}

/// The form for a record, when `editing`, or for a new record, each field's value as `read`
/// gives it: the fields that form shows, some of them disabled, none of those `withheld`.
fn drawn<M: Model>(
    form: &FormSpec<M>,
    (editing, withheld): (bool, &WithheldFields),
    read: &dyn Fn(&FieldSpec) -> Option<CellValue>,
    names: &Names<'_>,
    zone: &TimeZone,
) -> Vec<SectionView> {
    let hidden = form.hidden_in(editing, withheld);
    let disabled = form.disabled_in(editing);
    sections_of(
        (&form.fields, &form.conditions(editing, withheld)),
        (&form.blocks, &hidden, &disabled),
        form.sections.columns,
        read,
        names,
        zone,
    )
}

/// The sections of a form of `fields` but those `hidden`, those `disabled` shown so, with
/// `blocks` at its end, each field's value as `read` gives it; `conditions` say when a field
/// shows.
pub(super) fn sections_of(
    (fields, conditions): (&[FieldSpec], &[Condition]),
    (blocks, hidden, disabled): (&[crate::block::Block], &[&'static str], &[&'static str]),
    columns: Option<Columns>,
    read: &dyn Fn(&FieldSpec) -> Option<CellValue>,
    names: &Names<'_>,
    zone: &TimeZone,
) -> Vec<SectionView> {
    let form_columns = columns.map(Columns::count);
    let mut sections = vec![SectionView {
        step: None,
        tab: None,
        heading: None,
        description: None,
        collapsible: false,
        collapsed: false,
        aside: false,
        legend: None,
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
    // The columns of the section the fields are in, for a fieldset that sets none.
    let mut section_columns = form_columns;
    for spec in in_named_order(fields) {
        let parts = &spec.parts;
        let starts = parts.step.is_some() || parts.tab.is_some() || parts.fieldset.is_some();
        if spec.section.is_some() || starts {
            if parts.step.is_some() || parts.tab.is_some() {
                section_columns = form_columns;
            }
            let text = |text: &str| names.text(text);
            let section = spec.section.as_ref();
            if let Some(section) = section {
                section_columns = section.columns.map(Columns::count).or(form_columns);
            }
            let fieldset = parts.fieldset.as_ref();
            sections.push(SectionView {
                step: parts.step.as_ref().map(|part| PartView::of(part, names)),
                tab: parts.tab.as_ref().map(|part| PartView::of(part, names)),
                heading: section.map(|section| text(&section.heading)),
                description: section.and_then(|section| section.description.as_deref()).map(text),
                collapsible: section.is_some_and(|section| section.collapsible),
                collapsed: section.is_some_and(|section| section.collapsed),
                aside: section.is_some_and(|section| section.aside),
                legend: fieldset.map(|fieldset| text(&fieldset.legend)),
                columns: fieldset
                    .and_then(|fieldset| fieldset.columns)
                    .map(Columns::count)
                    .or(section_columns),
                fields: Vec::new(),
                blocks: Vec::new(),
            });
        }
        place(&mut sections, &spec.blocks);
        // What a morph-to's record is stands beside the record.
        if spec.control().is_none() || hidden.contains(&spec.field.name) || spec.drawn_by.is_some() {
            continue;
        }
        if let Some(section) = sections.last_mut() {
            let mut view = field_view(spec, read(spec), names, zone);
            let kind = spec.kind_field.map(|kind| kind.name);
            if let Some(kind) = fields.iter().find(|spec| Some(spec.field.name) == kind) {
                view.kind = Some(Box::new(field_view(kind, read(kind), names, zone)));
            }
            if disabled.contains(&spec.field.name) {
                // Nothing to fill in: it is never sent.
                view.disabled = true;
                view.autofocus = false;
                view.required = false;
            }
            section.fields.push(view);
        }
    }
    place(&mut sections, blocks);
    without_empty(&mut sections);
    // A field shown while another holds a value starts from that field's value in the record.
    let values: std::collections::HashMap<&str, String> = every_field(&sections)
        .map(|field| (field.name, field.value.clone()))
        .collect();
    for field in sections.iter_mut().flat_map(|section| section.fields.iter_mut()) {
        field.when = conditions
            .iter()
            .find(|condition| condition.field == field.name)
            .map(|condition| WhenView::of(condition, conditions, &values));
    }
    sections
}

/// The fields of `sections`, with those drawn in another: what a morph-to's record is.
pub(crate) fn every_field(sections: &[SectionView]) -> impl Iterator<Item = &FieldView> {
    sections
        .iter()
        .flat_map(|section| &section.fields)
        .flat_map(|field| [Some(field), field.kind.as_deref()])
        .flatten()
}

/// Takes away the runs with nothing to show. A step or a tab one starts stays, for the runs after
/// it, unless nothing at all is in it.
pub(crate) fn without_empty(sections: &mut Vec<SectionView>) {
    without_empty_parts(sections);
    sections.retain(|section| {
        !section.fields.is_empty() || !section.blocks.is_empty() || section.step.is_some() || section.tab.is_some()
    });
}

/// Takes away the steps and the tabs none of whose runs has anything to show, such as a tab of
/// fields the user isn't allowed.
fn without_empty_parts(sections: &mut [SectionView]) {
    let (mut in_step, mut in_tab) = (false, false);
    for section in sections.iter_mut().rev() {
        let shows = !section.fields.is_empty() || !section.blocks.is_empty();
        (in_step, in_tab) = (in_step || shows, in_tab || shows);
        if section.tab.is_some() {
            section.tab = section.tab.take().filter(|_| in_tab);
            in_tab = false;
        }
        if section.step.is_some() {
            section.step = section.step.take().filter(|_| in_step);
            (in_step, in_tab) = (false, false);
        }
    }
}

pub(super) fn field_view(spec: &FieldSpec, read: Option<CellValue>, names: &Names<'_>, zone: &TimeZone) -> FieldView {
    let field = &spec.field;
    let formats = Formats::new(names.lang);
    let cx = FieldContext {
        name: field.name,
        lang: names.lang,
        i18n: names.i18n,
        formats: &formats,
        zone,
        now: laravel::time::Timestamp::now(),
    };
    // Files, lists and maps are drawn in their own way; every other field by its kind.
    let kind = spec.fills();
    let drawn = kind.as_ref().map(|kind| kind.control(&cx));
    let control = drawn
        .as_ref()
        .map_or_else(|| spec.control().unwrap_or("text"), |drawn| drawn.shape.name());
    let control = match spec.layout {
        Some(layout @ (ChoiceLayout::Radio | ChoiceLayout::Buttons)) if control == "select" => layout.name(),
        _ => control,
    };
    // A list or map, as the template walks it.
    let items = match (&read, &field.kind) {
        (Some(CellValue::Json(json)), ValueShape::List(_) | ValueShape::Map(_)) => json.clone(),
        (_, ValueShape::Map(_)) => serde_json::Value::Object(serde_json::Map::new()),
        (_, ValueShape::List(_)) => serde_json::Value::Array(Vec::new()),
        _ => serde_json::Value::Null,
    };
    let value = match (read, &kind) {
        // A password is never shown, whatever the field is drawn as.
        (Some(_), _) if control == "password" || field.kind == ValueShape::Password => String::new(),
        (Some(CellValue::Json(_)), _) => String::new(),
        (Some(value), Some(kind)) => kind.fill(&value, &cx),
        (Some(value), None) => value.plain(),
        (None, _) => String::new(),
    };
    let drawn = drawn.unwrap_or_else(|| Control::of(Drawn::Text));
    let own_choices = match &drawn.shape {
        Drawn::Select(Some(choices)) => Some(choices),
        _ => None,
    };
    let mut options = match &field.kind {
        _ if let Some(choices) = own_choices => choices
            .iter()
            .map(|(value, label)| Choice {
                value: value.clone(),
                label: label.clone(),
                icon: None,
                color: None,
                edit: None,
            })
            .collect(),
        ValueShape::Choice(values) => choices(names, values, &spec.marks),
        ValueShape::List(item) => match &**item {
            ValueShape::Choice(values) => choices(names, values, &spec.marks),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    // A radio button can't be taken back, so nothing is a choice of its own.
    if matches!(control, "radio" | "buttons") && field.optional && options.iter().all(|choice| !choice.value.is_empty())
    {
        options.insert(
            0,
            Choice {
                value: String::new(),
                label: names.text("None"),
                icon: None,
                color: None,
                edit: None,
            },
        );
    }
    FieldView {
        view: match &drawn.shape {
            Drawn::View(view) => Some(view.clone()),
            _ => None,
        },
        name: field.name,
        id: format!("nv-field-{}", field.name),
        label: names.field(field.name, spec.label.as_deref()),
        control,
        value,
        // A list may be left empty; its own rules say otherwise.
        required: !field.optional && !matches!(control, "checkbox" | "tags" | "choices" | "rows" | "pairs" | "files"),
        step: drawn.step.clone(),
        min: drawn.min.clone(),
        max: drawn.max.clone(),
        decimal_keys: drawn.decimal_keys,
        money: spec.money(),
        options,
        searchable: match &field.kind {
            _ if let Some(choices) = own_choices => spec.searchable || choices.len() > SEARCH_ABOVE,
            ValueShape::Choice(values) => spec.searchable || values.len() > SEARCH_ABOVE,
            ValueShape::List(item) => match &**item {
                ValueShape::Choice(values) => {
                    spec.searchable || (values.len() > TICK_UP_TO && spec.layout != Some(ChoiceLayout::Checkboxes))
                }
                _ => false,
            },
            _ => false,
        },
        items,
        when: None,
        waits: None,
        suggestions: spec.suggestions.clone(),
        autofocus: spec.autofocus,
        columns: match &spec.row {
            Some(row) => row.columns(names, zone),
            None => columns(field, names),
        },
        owned: None,
        picker: None,
        kind: None,
        helper: spec.helper.as_deref().map(|text| names.text(text)),
        placeholder: spec.placeholder.as_deref().map(|text| names.text(text)),
        rows: match drawn.shape {
            Drawn::Textarea(rows) => Some(rows),
            Drawn::Markdown => Some(10),
            _ => None,
        },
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
        prefix: drawn.prefix.clone(),
        suffix: drawn.suffix.clone(),
        prefix_action: None,
        suffix_action: None,
    }
}

/// The same form without a field the cursor starts in: one drawn again in place, where the
/// cursor is somewhere already.
pub(crate) fn without_autofocus(sections: &mut [SectionView]) {
    for field in sections.iter_mut().flat_map(|section| &mut section.fields) {
        field.autofocus = false;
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
    let ValueShape::List(item) = &field.kind else {
        return Vec::new();
    };
    let ValueShape::Group(fields) = &**item else {
        return Vec::new();
    };
    fields.iter().map(|field| column(field, names)).collect()
}

/// One field of a row, under its name in words.
fn column(field: &Field, names: &Names<'_>) -> ColumnView {
    let control = control(field).unwrap_or("text");
    ColumnView {
        name: field.name,
        label: names.field(field.name, None),
        control,
        required: !field.optional && control != "checkbox",
        step: (field.kind == ValueShape::Number).then(|| "any".to_owned()),
        options: match &field.kind {
            ValueShape::Choice(values) => choices(names, values, &Marks::default()),
            _ => Vec::new(),
        },
        width: match control {
            "checkbox" => "max-content",
            "text" => WIDE,
            _ => "minmax(0, 1fr)",
        },
        ..ColumnView::default()
    }
}

/// The control a field is edited with.
/// The control a field is edited with, or `None` for one a form can't edit yet, such as a
/// struct inside the input struct.
pub(super) fn control(field: &Field) -> Option<&'static str> {
    Some(match &field.kind {
        ValueShape::Boolean => "checkbox",
        ValueShape::Integer | ValueShape::Number => "number",
        ValueShape::Choice(_) => "select",
        ValueShape::File => "file",
        ValueShape::Date => "date",
        ValueShape::Time => "time",
        ValueShape::DateTime | ValueShape::Moment => "datetime-local",
        ValueShape::List(item) if **item == ValueShape::File => "files",
        ValueShape::List(_) | ValueShape::Map(_) => match list_shape(&field.kind)? {
            ListShape::Tags => "tags",
            ListShape::Choices => "choices",
            ListShape::Rows { .. } | ListShape::Records { .. } => "rows",
            ListShape::Pairs => "pairs",
        },
        ValueShape::Group(_) | ValueShape::Other => return None,
        ValueShape::Password => "password",
        ValueShape::Text if field.name.ends_with("password") => "password",
        ValueShape::Text => "text",
    })
}

/// A field of one file or of several.
pub(super) fn is_file(kind: &ValueShape) -> bool {
    match kind {
        ValueShape::File => true,
        ValueShape::List(item) => **item == ValueShape::File,
        _ => false,
    }
}

/// The share of a row a text, a date with a time and a record's title take.
pub(crate) const WIDE: &str = "minmax(0, 2fr)";

/// One field of a row in a list of rows, as the template draws it.
#[derive(Debug, Default, Serialize)]
pub(crate) struct ColumnView {
    pub name: &'static str,
    pub label: String,
    pub control: &'static str,
    pub required: bool,
    pub step: Option<String>,
    pub min: Option<String>,
    pub max: Option<String>,
    /// An amount typed as people write it, as [`FieldView::decimal_keys`].
    pub decimal_keys: bool,
    /// As [`FieldView::money`].
    #[serde(skip)]
    pub money: Option<Money>,
    /// What stands before and after the box, such as an amount's `$`.
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub options: Vec<Choice>,
    /// A select picked in a list with a search box.
    pub searchable: bool,
    /// For a belongs-to that offers too many records to list: how the others are asked for.
    pub picker: Option<RowPickerView>,
    pub placeholder: Option<String>,
    /// For a belongs-to: the records the rows hold already and it doesn't offer, each kept by its
    /// own row.
    pub others: Vec<Choice>,
    /// Its share of the row: text the most, numbers and dates less, a box to tick its own size.
    pub width: &'static str,
}

impl FieldView {
    /// What the messages about the field call it.
    pub(crate) fn message_label(&self) -> Label {
        Label {
            text: self.label.clone(),
            money: self.money.clone(),
        }
    }

    /// Writes the values of its rows to be read, not typed over.
    pub(crate) fn write_rows(&mut self, formats: &Formats) {
        for row in self.items.as_array_mut().into_iter().flatten() {
            for column in &self.columns {
                if let Some(value) = row.get_mut(column.name)
                    && let Some(written) = value.as_str().and_then(|held| column.written(held, formats))
                {
                    *value = written.into();
                }
            }
        }
    }
}

impl ColumnView {
    /// The field `view` of a form, as each row draws it.
    pub(super) fn of(view: FieldView) -> Self {
        Self {
            width: match view.control {
                "checkbox" => "max-content",
                // An amount takes a number's share, with room for it beside its currency.
                "text" if view.decimal_keys => "minmax(7.5rem, 1fr)",
                "text" | "email" | "url" | "tel" | "datetime-local" => WIDE,
                _ => "minmax(0, 1fr)",
            },
            name: view.name,
            label: view.label,
            control: if view.control == "view" { "text" } else { view.control },
            required: view.required,
            step: view.step,
            min: view.min,
            max: view.max,
            decimal_keys: view.decimal_keys,
            money: view.money,
            prefix: view.prefix,
            suffix: view.suffix,
            options: view.options,
            searchable: view.searchable,
            picker: None,
            placeholder: view.placeholder,
            others: Vec::new(),
        }
    }

    /// `held`, what a row's box holds, as a page that only shows the row writes it: an amount with
    /// its currency, a date or a time in the language's format. `None` for what reads as it is.
    fn written(&self, held: &str, formats: &Formats) -> Option<String> {
        if let Some(money) = &self.money {
            let amount = held.replace(formats.decimal_separator(), ".").parse().ok()?;
            return Some(formats.money(amount, money.currency.code()));
        }
        match self.control {
            "date" => Some(formats.date(held.parse().ok()?)),
            "time" => Some(formats.time(held.parse().ok()?, false)),
            "datetime-local" => Some(formats.date_time(held.parse().ok()?, false)),
            _ => None,
        }
    }
}

/// Where a row's belongs-to asks for the records it offers: the same address for every row.
#[derive(Debug, Serialize)]
pub(crate) struct RowPickerView {
    /// Where the script asks for those that match what is typed.
    pub url: String,
    /// Where the form goes, without the script, to choose on a page of its own.
    pub choose: String,
}

#[cfg(test)]
mod tests {
    use super::fits_a_float;

    #[test]
    fn a_decimal_with_more_digits_than_a_float_is_told() {
        for same in ["0", "19.9900", "-0.05", "123456789012.25", "9007199254740992"] {
            assert!(fits_a_float(&same.parse().unwrap()), "{same}");
        }
        for rounded in ["12345678901234567.01", "9007199254740993", "0.12345678901234567891"] {
            assert!(!fits_a_float(&rounded.parse().unwrap()), "{rounded}");
        }
    }
}

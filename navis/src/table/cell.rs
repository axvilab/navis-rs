//! Cells: a model's value read into a plain form, and shown as the column asks.

use laravel::db::Value;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::{Timestamp, tz::TimeZone};
use serde::Serialize;

use super::{Align, Color, ColumnSpec, Look, of_value, text_of};
use crate::block::{Block, CodeLanguage, Token, tokens};
use crate::form::probe::ValueShape;
use crate::icon::Icon;
pub(crate) use crate::kind::CellContext;
use crate::kind::{CellContent, Shape, Shows};

/// What a column holds. The database value says it even when the value is empty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Text,
    /// A whole number.
    Integer,
    /// A number with a fraction.
    Number,
    Boolean,
    Date,
    Time,
    /// A date and time without a zone.
    DateTime,
    /// A point in time.
    Moment,
    /// Bytes, JSON, vectors: shown as text when they can be, never searched or sorted.
    Other,
}

impl Kind {
    /// The same kind as an input's field has it: what the search and the filters decide by.
    pub(crate) const fn field_kind(self) -> ValueShape {
        match self {
            Self::Text => ValueShape::Text,
            Self::Integer => ValueShape::Integer,
            Self::Number => ValueShape::Number,
            Self::Boolean => ValueShape::Boolean,
            Self::Date => ValueShape::Date,
            Self::Time => ValueShape::Time,
            Self::DateTime => ValueShape::DateTime,
            Self::Moment => ValueShape::Moment,
            Self::Other => ValueShape::Other,
        }
    }
}

/// A value as the database gave it, which a [kind](crate::kind) shows: the model's column, a
/// related record's or an aggregate's. An empty value never reaches a kind.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum CellValue {
    Text(String),
    Integer(i128),
    Number(f64),
    Boolean(bool),
    Date(Date),
    Time(Time),
    DateTime(DateTime),
    Moment(Timestamp),
    /// What a JSON column holds: a list, a map, or anything else.
    Json(serde_json::Value),
}

impl CellValue {
    /// The value as plain text: what a badge's colour is looked up by and what "copy" copies.
    pub fn plain(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Integer(number) => number.to_string(),
            Self::Number(number) => number.to_string(),
            Self::Boolean(flag) => flag.to_string(),
            Self::Date(date) => date.to_string(),
            Self::Time(time) => time.to_string(),
            Self::DateTime(moment) => moment.to_string(),
            Self::Moment(moment) => moment.to_string(),
            Self::Json(json) => json.to_string(),
        }
    }

    /// The value as a number: a number, or text that reads as one.
    pub fn as_number(&self) -> Option<f64> {
        match self {
            // Money and counts fit a float's 53 bits of whole numbers; beyond that the last
            // digits of a formatted amount are rounded.
            #[allow(clippy::cast_precision_loss)]
            Self::Integer(number) => Some(*number as f64),
            Self::Number(number) => Some(*number),
            Self::Text(text) => text.trim().parse().ok(),
            _ => None,
        }
    }

    /// The date and time; a moment's as the clocks in `zone` show it, a date's at midnight.
    pub fn as_date_time(&self, zone: &TimeZone) -> Option<DateTime> {
        match self {
            Self::Date(date) => Some(date.at(0, 0, 0, 0)),
            Self::DateTime(moment) => Some(*moment),
            Self::Moment(moment) => Some(zone.to_datetime(*moment)),
            _ => None,
        }
    }

    /// The moment; a date and time without a zone, or a date, read as UTC.
    pub fn as_moment(&self) -> Option<Timestamp> {
        match self {
            Self::Moment(moment) => Some(*moment),
            Self::DateTime(moment) => TimeZone::UTC.to_timestamp(*moment).ok(),
            Self::Date(date) => TimeZone::UTC.to_timestamp(date.at(0, 0, 0, 0)).ok(),
            _ => None,
        }
    }
}

/// Reads a database value: its kind, and the value unless it is empty.
pub(crate) fn read(value: Value<'_>) -> (Kind, Option<CellValue>) {
    match value {
        Value::Boolean(value) => (Kind::Boolean, value.map(CellValue::Boolean)),
        Value::SmallInteger(value) => (Kind::Integer, value.map(|n| CellValue::Integer(n.into()))),
        Value::Integer(value) => (Kind::Integer, value.map(|n| CellValue::Integer(n.into()))),
        Value::BigInteger(value) => (Kind::Integer, value.map(|n| CellValue::Integer(n.into()))),
        Value::UnsignedInteger(value) => (Kind::Integer, value.map(|n| CellValue::Integer(n.into()))),
        Value::Real(value) => (Kind::Number, value.map(|n| CellValue::Number(n.into()))),
        Value::Double(value) => (Kind::Number, value.map(CellValue::Number)),
        Value::Text(value) => (Kind::Text, value.map(|text| CellValue::Text(text.into_owned()))),
        Value::Date(value) => (Kind::Date, value.map(CellValue::Date)),
        Value::Time(value) => (Kind::Time, value.map(CellValue::Time)),
        Value::DateTime(value) => (Kind::DateTime, value.map(CellValue::DateTime)),
        Value::Timestamp(value) => (Kind::Moment, value.map(CellValue::Moment)),
        Value::Decimal(value) => {
            let number = value.and_then(|decimal| decimal.to_string().parse().ok());
            (Kind::Number, number.map(CellValue::Number))
        }
        Value::Uuid(value) => (Kind::Other, value.map(|id| CellValue::Text(id.to_string()))),
        Value::Ulid(value) => (Kind::Text, value.map(|id| CellValue::Text(id.to_string()))),
        Value::Json(value) => (
            Kind::Other,
            value
                .and_then(|json| serde_json::to_value(&json).ok())
                .map(CellValue::Json),
        ),
        Value::Binary(value) => (
            Kind::Other,
            value.map(|bytes| CellValue::Text(format!("{} bytes", bytes.len()))),
        ),
        Value::Vector(value) => (
            Kind::Other,
            value.map(|vector| CellValue::Text(format!("{} numbers", vector.len()))),
        ),
        // A kind of value newer than this code: nothing to show yet.
        _ => (Kind::Other, None),
    }
}

/// One cell, as the list template draws it.
#[derive(Debug, Serialize)]
pub(crate) struct Cell {
    /// The column's name.
    pub name: String,
    pub align: &'static str,
    /// `text`, `badge`, `icon`, `block`, `picture`, `swatch` or `code`.
    pub kind: &'static str,
    pub text: String,
    pub color: Option<&'static str>,
    /// The icon as SVG, for an `icon` cell.
    pub icon: Option<String>,
    /// The value is empty, so `text` is the placeholder.
    pub placeholder: bool,
    /// The record holds no value here: a record's page may leave it out. Not so for a value
    /// the user may not see, which is a placeholder too.
    #[serde(skip)]
    pub empty: bool,
    /// What the copy button copies.
    pub copy: Option<String>,
    /// A quieter line under the value.
    pub description: Option<String>,
    /// Where the value leads, and whether in a new tab.
    pub url: Option<String>,
    pub new_tab: bool,
    pub tooltip: Option<String>,
    /// The icon before the value, as SVG.
    pub lead: Option<String>,
    /// How many more values there are than the text names, as "+3": kept apart, so a long
    /// text that ends in an ellipsis still shows it.
    pub more: Option<String>,
    /// Every value of a list that "+3" shows in the cell when clicked.
    pub all: Option<String>,
    /// A to-many column's related records, each with where it leads: a record's page shows
    /// them as chips.
    pub items: Vec<CellItem>,
    /// What a kind shows as a block.
    pub block: Option<Block>,
    /// The pieces of a `code` cell's text, each with its colour, and the language they are in.
    pub tokens: Vec<Token>,
    #[serde(skip)]
    language: Option<CodeLanguage>,
    /// The stored picture of a `picture` cell that holds one.
    pub picture: Option<Picture>,
    /// The user may change the value in the table.
    pub edit: Option<CellEdit>,
}

/// How a cell's value is changed in the table.
#[derive(Debug, Serialize)]
pub(crate) struct CellEdit {
    /// Where the new value is sent.
    pub url: String,
    /// What its control starts with: `1` or `0` for a switch.
    pub value: String,
}

/// A stored picture in a cell.
#[derive(Debug, Serialize)]
pub(crate) struct Picture {
    /// Where the browser loads it from; none when its disk gives no address.
    pub url: Option<String>,
    /// The title of the record it belongs to.
    pub alt: String,
    pub round: bool,
    /// Its path and disk, for [`Cell::find_picture`].
    #[serde(skip)]
    path: String,
    #[serde(skip)]
    disk: String,
}

impl Cell {
    /// Asks the picture's disk where the browser loads it from, when the cell shows one.
    pub(crate) async fn find_picture(&mut self) {
        if self.placeholder {
            return;
        }
        if let Some(picture) = &mut self.picture {
            picture.url = crate::form::upload::picture_address(&picture.path, &picture.disk).await;
        }
    }

    /// Makes `text` what the cell shows, cut into its colours in a cell of code.
    pub(crate) fn show_text(&mut self, text: String) {
        if let Some(language) = self.language {
            self.tokens = tokens(&text, language);
        }
        self.text = text;
    }

    /// The value alone, in words rather than as an icon, as a heading over rows shows it.
    pub(crate) fn bare(self) -> Self {
        let icon = self.kind == "icon";
        Self {
            kind: if icon { "text" } else { self.kind },
            color: self.color.filter(|_| !icon),
            copy: None,
            description: None,
            url: None,
            tooltip: None,
            edit: None,
            ..self
        }
    }

    /// Says whose picture the cell shows, unless it is said already.
    pub(crate) fn name_picture(&mut self, title: &str) {
        if let Some(picture) = &mut self.picture
            && picture.alt.is_empty()
        {
            title.clone_into(&mut picture.alt);
        }
    }

    /// Makes the cell one of an empty value: what the column shows for it, else a dash, or an
    /// empty picture among pictures.
    fn leave_empty(&mut self, placeholder: Option<&str>, image: bool, cx: &CellContext<'_>) {
        self.placeholder = true;
        self.empty = true;
        self.copy = None;
        self.text = match placeholder {
            Some(text) => cx.i18n.get(cx.lang, text, &[]),
            None if image => {
                self.kind = "picture";
                String::new()
            }
            None => "—".into(),
        };
    }
}

/// A related record in a to-many column's cell.
#[derive(Debug, Serialize)]
pub(crate) struct CellItem {
    pub title: String,
    pub url: Option<String>,
}

/// Where a column's cells sit: as it says, else numbers and money at the end.
pub(crate) fn align_of<M>(column: &ColumnSpec<M>, kind: Option<Kind>) -> Align {
    if let Some(align) = column.align {
        return align;
    }
    // A relation's column shows the related record's words, not the key the row holds.
    if column.leads_to_one() {
        return Align::Start;
    }
    by_kind(column.look(), kind)
}

/// Where a kind puts its value; without one, numbers at the end.
fn by_kind(look: Look<'_>, kind: Option<Kind>) -> Align {
    match look.kind {
        Some(shows) => shows.align(),
        None if !look.choices && matches!(kind, Some(Kind::Integer | Kind::Number)) => Align::End,
        None => Align::Start,
    }
}

/// The cell of `column` for one model.
pub(crate) fn cell<M: std::fmt::Debug>(column: &ColumnSpec<M>, model: &M, cx: &CellContext<'_>) -> Cell {
    let (kind, value) = read(column.read.value(model));
    shown(column, column.look(), kind, value, model, cx)
}

/// The cell of a relation's `column` for one model showing `value`, a column of the related
/// record, as `look` says, which the column's own settings make over the related resource's.
pub(crate) fn related<M>(
    column: &ColumnSpec<M>,
    look: Look<'_>,
    value: Value<'_>,
    model: &M,
    cx: &CellContext<'_>,
) -> Cell {
    let (kind, value) = read(value);
    let mut cell = shown(column, look, kind, value, model, cx);
    if column.align.is_none() {
        cell.align = by_kind(look, Some(kind)).as_str();
    }
    cell
}

/// The cell of `column` for one model, showing `value` of this kind as `look` says.
fn shown<M>(
    column: &ColumnSpec<M>,
    look: Look<'_>,
    kind: Kind,
    value: Option<CellValue>,
    model: &M,
    cx: &CellContext<'_>,
) -> Cell {
    let mut cell = Cell {
        more: None,
        all: None,
        items: Vec::new(),
        name: column.name.to_string(),
        align: align_of(column, Some(kind)).as_str(),
        kind: "text",
        text: String::new(),
        color: None,
        icon: None,
        placeholder: false,
        empty: false,
        copy: None,
        description: text_of(&column.description, model),
        url: text_of(&column.url, model).and_then(crate::url::link_address),
        new_tab: column.new_tab,
        tooltip: text_of(&column.tooltip, model),
        lead: None,
        block: None,
        tokens: Vec::new(),
        language: None,
        picture: None,
        edit: None,
    };
    let Some(value) = value else {
        let image = look.kind.is_some_and(Shows::is_image);
        cell.leave_empty(column.placeholder.as_deref(), image, cx);
        return cell;
    };
    let plain = value.plain();
    if column.copyable && plain != crate::encrypted::HIDDEN {
        cell.copy = Some(plain.clone());
    }
    let lead = of_value(look.icons, &plain).or(look.icon);
    cell.lead = lead.map(|icon| icon.svg("nv-icon"));
    // What the row says wins over what its value does.
    let by_row = column.color_by.as_ref().and_then(|color| color(model));
    let color = by_row.or_else(|| of_value(look.colors, &plain));
    let Some(shows) = look.kind else {
        automatic_cell(&mut cell, look, &value, color, column.limit, cx);
        return cell;
    };
    let cx = CellContext {
        seconds: look.seconds,
        choices: look.choices,
        ..*cx
    };
    let content = shows.show(&value, &cx);
    if matches!(&content.shape, Shape::Picture { paths, .. } if paths.is_empty()) {
        cell.leave_empty(column.placeholder.as_deref(), true, &cx);
        return cell;
    }
    put(&mut cell, content, look, color, &plain, column.limit, &cx);
    cell
}

/// `value` in words, as a column that looks so writes it: what stands under the column.
pub(crate) fn text(look: Look<'_>, value: &CellValue, cx: &CellContext<'_>) -> String {
    let cx = CellContext {
        seconds: look.seconds,
        choices: look.choices,
        ..*cx
    };
    match look.kind.map(|shows| shows.show(value, &cx)) {
        Some(content) if !content.text.is_empty() => content.text,
        _ => automatic(value, look.seconds, &cx),
    }
}

/// A value without a kind, shown by its type: a boolean as an icon, an enum's value in words,
/// a number, a date or a time as the reader's language writes it, the rest as it is.
fn automatic_cell(
    cell: &mut Cell,
    look: Look<'_>,
    value: &CellValue,
    color: Option<Color>,
    limit: Option<usize>,
    cx: &CellContext<'_>,
) {
    match value {
        CellValue::Boolean(flag) => boolean(cell, *flag, cx),
        // An enum's value in words, translated, as its badge, form and filter read it.
        CellValue::Text(text) if look.choices => {
            cell.color = color.map(Color::as_str);
            cell.text = cx.i18n.get(cx.lang, &crate::resource::words(text), &[]);
        }
        other => cell.text = limited(automatic(other, look.seconds, cx), limit),
    }
}

/// What a kind shows, put in the cell: a badge or an icon takes its own colour, else `color`,
/// the column's for the row or the value.
fn put(
    cell: &mut Cell,
    content: CellContent,
    look: Look<'_>,
    color: Option<Color>,
    plain: &str,
    limit: Option<usize>,
    cx: &CellContext<'_>,
) {
    match content.shape {
        Shape::Text => {
            cell.text = limited(content.text, limit);
            if let Some(color) = content.color {
                cell.color = Some(color.as_str());
            }
        }
        Shape::Badge => {
            cell.kind = "badge";
            cell.text = content.text;
            cell.color = Some(content.color.or(color).unwrap_or(Color::Neutral).as_str());
        }
        Shape::Icon(icon) => {
            cell.kind = "icon";
            cell.text = content.text;
            cell.icon = Some(icon.svg("nv-icon"));
            cell.color = Some(content.color.or(color).unwrap_or(Color::Neutral).as_str());
        }
        Shape::Block(block) => {
            cell.kind = "block";
            cell.text = plain.to_owned();
            cell.block = Some(*block);
        }
        Shape::Picture { paths, disk, round } => {
            cell.kind = "picture";
            let others = paths.len().saturating_sub(1);
            if others > 0 {
                cell.more = Some(cx.i18n.get(cx.lang, "+:count", &[("count", others.to_string())]));
            }
            cell.picture = paths.into_iter().next().map(|path| Picture {
                url: None,
                alt: String::new(),
                round,
                path,
                disk: disk.unwrap_or_else(|| look.disk.unwrap_or("public").to_owned()),
            });
        }
        Shape::Swatch => {
            cell.kind = "swatch";
            cell.text = content.text;
        }
        Shape::Code(language) => {
            cell.kind = "code";
            cell.language = Some(language);
            cell.show_text(limited(content.text, limit));
        }
    }
}

/// A value shown by its type alone; a time with its seconds when `seconds`.
fn automatic(value: &CellValue, seconds: bool, cx: &CellContext<'_>) -> String {
    match value {
        CellValue::Number(number) => cx.formats.number_between(*number, 0, 2),
        CellValue::Date(date) => cx.formats.date(*date),
        CellValue::Time(time) => cx.formats.time(*time, seconds),
        CellValue::DateTime(moment) => cx.formats.date_time(*moment, seconds),
        CellValue::Moment(moment) => cx.formats.date_time(cx.zone.to_datetime(*moment), seconds),
        // Whole numbers stay as they are: an id of 1234 is not "1,234".
        other => other.plain(),
    }
}

/// A boolean as an icon: a check or a cross, read out as "Yes" or "No". "No" is a usual state,
/// not a problem: its cross is grey.
fn boolean(cell: &mut Cell, flag: bool, cx: &CellContext<'_>) {
    let (icon, color, label) = if flag {
        (Icon::CircleCheck, Color::Success, "Yes")
    } else {
        (Icon::CircleX, Color::Neutral, "No")
    };
    cell.kind = "icon";
    cell.icon = Some(icon.svg("nv-icon"));
    cell.color = Some(color.as_str());
    cell.text = cx.i18n.get(cx.lang, label, &[]);
}

/// `text` cut to `limit` characters, with "…" when something was cut.
pub(crate) fn limited(text: String, limit: Option<usize>) -> String {
    match limit {
        Some(limit) if text.chars().count() > limit => {
            let mut cut: String = text.chars().take(limit).collect();
            cut.truncate(cut.trim_end().len());
            cut.push('…');
            cut
        }
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::{CellValue, Kind, limited, read};
    use laravel::db::Value;

    #[test]
    fn an_empty_value_still_says_its_kind() {
        assert_eq!(read(Value::BigInteger(None)), (Kind::Integer, None));
        assert_eq!(
            read(Value::Boolean(Some(true))),
            (Kind::Boolean, Some(CellValue::Boolean(true)))
        );
        assert_eq!(
            read(Value::Text(Some("Rope".into()))),
            (Kind::Text, Some(CellValue::Text("Rope".into())))
        );
    }

    #[test]
    fn long_text_is_cut_on_characters_not_bytes() {
        assert_eq!(limited("Якір адміралтейський".into(), Some(4)), "Якір…");
        assert_eq!(
            limited("Rope and chain".into(), Some(5)),
            "Rope…",
            "no space before the dots"
        );
        assert_eq!(limited("Rope".into(), Some(10)), "Rope");
        assert_eq!(limited("Rope".into(), None), "Rope");
    }
}

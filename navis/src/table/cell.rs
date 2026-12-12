//! Cells: a model's value read into a plain form, and shown as the column asks.

use laravel::db::Value;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::{Timestamp, tz::TimeZone};
use serde::Serialize;

use super::{Align, Color, ColumnSpec, Look, Show, text_of};
use crate::form::probe::FieldKind;
use crate::format::Formats;
use crate::i18n::I18n;
use crate::icon::{IconSet, alias};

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
    pub(crate) const fn field_kind(self) -> FieldKind {
        match self {
            Self::Text => FieldKind::Text,
            Self::Integer => FieldKind::Integer,
            Self::Number => FieldKind::Number,
            Self::Boolean => FieldKind::Boolean,
            Self::Date => FieldKind::Date,
            Self::Time => FieldKind::Time,
            Self::DateTime => FieldKind::DateTime,
            Self::Moment => FieldKind::Moment,
            Self::Other => FieldKind::Other,
        }
    }
}

/// A value read from a model.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Scalar {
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

impl Scalar {
    /// The value as plain text: what a badge's colour is looked up by and what "copy" copies.
    pub(crate) fn plain(&self) -> String {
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

    fn as_number(&self) -> Option<f64> {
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

    /// The date and time; a moment's as the clocks in `zone` show it.
    fn as_date_time(&self, zone: &TimeZone) -> Option<DateTime> {
        match self {
            Self::Date(date) => Some(date.at(0, 0, 0, 0)),
            Self::DateTime(moment) => Some(*moment),
            Self::Moment(moment) => Some(zone.to_datetime(*moment)),
            _ => None,
        }
    }

    fn as_moment(&self) -> Option<Timestamp> {
        match self {
            Self::Moment(moment) => Some(*moment),
            Self::DateTime(moment) => TimeZone::UTC.to_timestamp(*moment).ok(),
            Self::Date(date) => TimeZone::UTC.to_timestamp(date.at(0, 0, 0, 0)).ok(),
            _ => None,
        }
    }
}

/// Reads a database value: its kind, and the value unless it is empty.
pub(crate) fn read(value: Value<'_>) -> (Kind, Option<Scalar>) {
    match value {
        Value::Boolean(value) => (Kind::Boolean, value.map(Scalar::Boolean)),
        Value::SmallInteger(value) => (Kind::Integer, value.map(|n| Scalar::Integer(n.into()))),
        Value::Integer(value) => (Kind::Integer, value.map(|n| Scalar::Integer(n.into()))),
        Value::BigInteger(value) => (Kind::Integer, value.map(|n| Scalar::Integer(n.into()))),
        Value::UnsignedInteger(value) => (Kind::Integer, value.map(|n| Scalar::Integer(n.into()))),
        Value::Real(value) => (Kind::Number, value.map(|n| Scalar::Number(n.into()))),
        Value::Double(value) => (Kind::Number, value.map(Scalar::Number)),
        Value::Text(value) => (Kind::Text, value.map(|text| Scalar::Text(text.into_owned()))),
        Value::Date(value) => (Kind::Date, value.map(Scalar::Date)),
        Value::Time(value) => (Kind::Time, value.map(Scalar::Time)),
        Value::DateTime(value) => (Kind::DateTime, value.map(Scalar::DateTime)),
        Value::Timestamp(value) => (Kind::Moment, value.map(Scalar::Moment)),
        Value::Decimal(value) => {
            let number = value.and_then(|decimal| decimal.to_string().parse().ok());
            (Kind::Number, number.map(Scalar::Number))
        }
        Value::Uuid(value) => (Kind::Other, value.map(|id| Scalar::Text(id.to_string()))),
        Value::Ulid(value) => (Kind::Text, value.map(|id| Scalar::Text(id.to_string()))),
        Value::Json(value) => (
            Kind::Other,
            value
                .and_then(|json| serde_json::to_value(&json).ok())
                .map(Scalar::Json),
        ),
        Value::Binary(value) => (
            Kind::Other,
            value.map(|bytes| Scalar::Text(format!("{} bytes", bytes.len()))),
        ),
        Value::Vector(value) => (
            Kind::Other,
            value.map(|vector| Scalar::Text(format!("{} numbers", vector.len()))),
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
    /// `text`, `badge` or `icon`.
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
}

/// A related record in a to-many column's cell.
#[derive(Debug, Serialize)]
pub(crate) struct CellItem {
    pub title: String,
    pub url: Option<String>,
}

/// What a cell needs to show a value in the reader's language.
pub(crate) struct CellContext<'a> {
    pub lang: &'a str,
    pub i18n: &'a I18n,
    pub formats: &'a Formats,
    pub icons: &'a IconSet,
    pub now: Timestamp,
    /// The zone whose clocks moments are shown by.
    pub zone: &'a TimeZone,
}

/// Where a column's cells sit: as it says, else numbers and money at the end.
pub(crate) fn align_of<M>(column: &ColumnSpec<M>, kind: Option<Kind>) -> Align {
    if let Some(align) = column.align {
        return align;
    }
    // A relation's column shows the related record's words, not the key the row holds.
    if column.relation.is_some() {
        return Align::Start;
    }
    let numeric = matches!(column.show, Show::Money { .. } | Show::Number { .. })
        || (column.show == Show::Auto && matches!(kind, Some(Kind::Integer | Kind::Number)));
    if numeric { Align::End } else { Align::Start }
}

/// The cell of `column` for one model.
pub(crate) fn cell<M>(column: &ColumnSpec<M>, model: &M, cx: &CellContext<'_>) -> Cell {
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
        let numeric = matches!(look.show, Show::Money { .. } | Show::Number { .. })
            || (*look.show == Show::Auto && !look.choices && matches!(kind, Kind::Integer | Kind::Number));
        cell.align = if numeric { Align::End } else { Align::Start }.as_str();
    }
    cell
}

/// The cell of `column` for one model, showing `value` of this kind as `look` says.
fn shown<M>(
    column: &ColumnSpec<M>,
    look: Look<'_>,
    kind: Kind,
    value: Option<Scalar>,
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
        url: text_of(&column.url, model),
        new_tab: column.new_tab,
        tooltip: text_of(&column.tooltip, model),
        lead: None,
    };
    let Some(value) = value else {
        cell.text = column
            .placeholder
            .as_deref()
            .map_or_else(|| "—".into(), |text| cx.i18n.get(cx.lang, text, &[]));
        cell.placeholder = true;
        cell.empty = true;
        return cell;
    };
    if column.copyable {
        cell.copy = Some(value.plain());
    }
    let plain = value.plain();
    let lead = look
        .icons
        .iter()
        .find(|(text, _)| *text == plain)
        .map(|(_, icon)| *icon)
        .or(look.icon);
    cell.lead = lead.map(|icon| icon.svg("nv-icon"));
    match look.show {
        Show::Auto => match &value {
            Scalar::Boolean(flag) => boolean(&mut cell, *flag, cx),
            // An enum's value in words, translated, as its badge, form and filter read it.
            Scalar::Text(text) if look.choices => {
                cell.color = look
                    .colors
                    .iter()
                    .find(|(value, _)| value == text)
                    .map(|(_, color)| color.as_str());
                cell.text = cx.i18n.get(cx.lang, &crate::resource::words(text), &[]);
            }
            other => cell.text = limited(automatic(other, look.seconds, cx), column.limit),
        },
        Show::Badge => {
            let color = look
                .colors
                .iter()
                .find(|(text, _)| *text == plain)
                .map_or(Color::Neutral, |(_, color)| *color);
            cell.kind = "badge";
            cell.color = Some(color.as_str());
            // The colour follows the stored value; the text is the value in words, translated.
            cell.text = cx.i18n.get(cx.lang, &crate::resource::words(&plain), &[]);
        }
        Show::Money { currency, minor } => {
            cell.text = value.as_number().map_or_else(
                || value.plain(),
                |amount| {
                    // Kept in the currency's smallest unit: cents for USD, yen for JPY.
                    let amount = if *minor {
                        amount / 10f64.powi(cx.formats.currency_digits(currency.code()) as i32)
                    } else {
                        amount
                    };
                    cx.formats.money(amount, currency.code())
                },
            );
        }
        Show::Number { decimals } => {
            cell.text = value
                .as_number()
                .map_or_else(|| value.plain(), |number| cx.formats.number(number, *decimals));
        }
        Show::Date => {
            cell.text = value
                .as_date_time(cx.zone)
                .map_or_else(|| value.plain(), |moment| cx.formats.date(moment.date()));
        }
        Show::DateTime => {
            cell.text = value
                .as_date_time(cx.zone)
                .map_or_else(|| value.plain(), |moment| cx.formats.date_time(moment, look.seconds));
        }
        Show::Time => {
            cell.text = match &value {
                Scalar::Time(time) => cx.formats.time(*time, look.seconds),
                other => other
                    .as_date_time(cx.zone)
                    .map_or_else(|| other.plain(), |moment| cx.formats.time(moment.time(), look.seconds)),
            };
        }
        Show::Since => {
            cell.text = value
                .as_moment()
                .map_or_else(|| value.plain(), |moment| cx.formats.since(moment, cx.now));
        }
    }
    cell
}

/// A value shown by its type alone; a time with its seconds when `seconds`.
fn automatic(value: &Scalar, seconds: bool, cx: &CellContext<'_>) -> String {
    match value {
        Scalar::Number(number) => cx.formats.number_between(*number, 0, 2),
        Scalar::Date(date) => cx.formats.date(*date),
        Scalar::Time(time) => cx.formats.time(*time, seconds),
        Scalar::DateTime(moment) => cx.formats.date_time(*moment, seconds),
        Scalar::Moment(moment) => cx.formats.date_time(cx.zone.to_datetime(*moment), seconds),
        // Whole numbers stay as they are: an id of 1234 is not "1,234".
        other => other.plain(),
    }
}

/// A boolean as an icon: a check or a cross, read out as "Yes" or "No". "No" is a usual state,
/// not a problem: its cross is grey.
fn boolean(cell: &mut Cell, flag: bool, cx: &CellContext<'_>) {
    let (icon, color, label) = if flag {
        (alias::TABLE_BOOLEAN_TRUE, Color::Success, "Yes")
    } else {
        (alias::TABLE_BOOLEAN_FALSE, Color::Neutral, "No")
    };
    cell.kind = "icon";
    cell.icon = cx.icons.get(icon).map(|icon| icon.svg("nv-icon"));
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
    use super::{Kind, Scalar, limited, read};
    use laravel::db::Value;

    #[test]
    fn an_empty_value_still_says_its_kind() {
        assert_eq!(read(Value::BigInteger(None)), (Kind::Integer, None));
        assert_eq!(
            read(Value::Boolean(Some(true))),
            (Kind::Boolean, Some(Scalar::Boolean(true)))
        );
        assert_eq!(
            read(Value::Text(Some("Rope".into()))),
            (Kind::Text, Some(Scalar::Text("Rope".into())))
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

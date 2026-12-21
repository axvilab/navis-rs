//! Kinds: how a column, a record page's detail and a related card show a value, what a table's
//! filter asks for, and how a form's field is edited.
//!
//! A kind is a value that implements [`ColumnKind<T>`] for the values of `T` it can show. The
//! column's options `.money(..)`, `.date()` or `.badge()` are short for `.kind(..)` with one of
//! the kinds here, and a plugin adds its own the same way:
//!
//! ```
//! use navis::kind::{CellContent, CellContext, CellValue, ColumnKind};
//! use navis::{Color, Numerical};
//!
//! /// A share of 1 as a percentage, red below zero.
//! pub struct Percent;
//!
//! impl<T: Numerical> ColumnKind<T> for Percent {
//!     fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
//!         let Some(share) = value.as_number() else {
//!             return CellContent::text(value.plain());
//!         };
//!         let text = format!("{}%", cx.number(share * 100.0, 1));
//!         if share < 0.0 { CellContent::badge(text).color(Color::Danger) } else { CellContent::text(text) }
//!     }
//! }
//! ```
//!
//! `table.column(Product::margin).kind(Percent)` then shows it in the table, and
//! `view.detail(Product::margin).kind(Percent)` on the record's page; on a column of text it
//! doesn't compile. A table, a record's page and a related card draw a cell the same way: the
//! column's link, tooltip, icon, copy button and helper go around what the kind shows.
//!
//! A filter's kind is a value that implements [`FilterKind<T>`]: `table.filter(Product::stock)
//! .kind(LowStock { few: 5 })`. A field's kind is a value that implements [`FieldKind<T>`]:
//! `form.field(Product::weight).kind(Weight)`.

use std::any::Any;
use std::sync::Arc;

use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::{Timestamp, tz::TimeZone};

use crate::block::{Block, CodeLanguage};
use crate::format::Formats;
use crate::i18n::I18n;
use crate::icon::Icon;
use crate::look::{Align, Color};
use crate::value::{Dated, FilePath, Numerical, Textual, Timed, WholeNumber};
use crate::{Currency, resource};

pub use crate::table::cell::CellValue;
pub use field::{Control, FieldContext, FieldKind, InputType, MarkdownKind, PasswordKind, Sent, TextareaKind};
pub(crate) use field::{Drawn, Fills, Reading, by_type};
#[cfg(test)]
pub(crate) use filter::in_minor_units;
pub use filter::{
    ChoiceFilter, DateRangeFilter, FilterContext, FilterControl, FilterKind, FilterValue, NumberRangeFilter, RangeOf,
    RowFilterKind, TextFilter, YesNoFilter,
};
pub(crate) use filter::{ControlShape, Filters, ValueOf, value_as};

mod field;
mod filter;

/// How a column, a record page's detail and a related card show a value of `T`.
///
/// `T` is the type of the column, as the model declares it: the impl says which types the kind
/// shows, `impl<T: navis::Numerical> ColumnKind<T> for Percent`, and on a column of another type
/// `.kind(Percent)` doesn't compile. The value arrives as the database gave it, as a
/// [`CellValue`], whether the column is the model's, a related record's or a count.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't show a value of `{T}`",
    label = "not a kind for a column of `{T}`",
    note = "a kind shows the types its `impl ColumnKind<T>` names, such as `impl<T: navis::Numerical> ColumnKind<T> for Percent`; pick a kind for this column's type, or a column of a type the kind shows"
)]
pub trait ColumnKind<T>: Send + Sync + 'static {
    /// What the cell shows for a value; an empty value shows the column's placeholder and
    /// never comes here.
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent;

    /// Where the value sits in a table's cell, unless the column says: at the start by default,
    /// at the end for amounts that are read down a column.
    fn align(&self) -> Align {
        Align::Start
    }
}

/// What a kind shows in a cell: text, a badge, an icon or a block. The column's link, tooltip,
/// icon before the value, copy button and helper go around it.
#[derive(Clone, Debug)]
pub struct CellContent {
    pub(crate) shape: Shape,
    pub(crate) text: String,
    pub(crate) color: Option<Color>,
}

#[derive(Clone, Debug)]
pub(crate) enum Shape {
    Text,
    Badge,
    Icon(Icon),
    Block(Box<Block>),
    /// The stored pictures at `paths`, the first of them shown.
    Picture {
        paths: Vec<String>,
        disk: Option<String>,
        round: bool,
    },
    /// A dot of the colour the text is, `#rgb` or `#rrggbb`.
    Swatch,
    /// The text in a fixed-width font, coloured by its language.
    Code(CodeLanguage),
}

impl CellContent {
    /// The value as text. A column's `.limit(..)` cuts it.
    pub fn text(text: impl Into<String>) -> Self {
        Self {
            shape: Shape::Text,
            text: text.into(),
            color: None,
        }
    }

    /// The value as a badge, coloured as the column's `.color_by(..)` says for the row, else its
    /// `.color_for(..)` for the value, else grey, unless [`color`](Self::color) says.
    pub fn badge(text: impl Into<String>) -> Self {
        Self {
            shape: Shape::Badge,
            ..Self::text(text)
        }
    }

    /// The value as an icon alone; `label` is what a screen reader reads.
    pub fn icon(icon: Icon, label: impl Into<String>) -> Self {
        Self {
            shape: Shape::Icon(icon),
            ..Self::text(label)
        }
    }

    /// The value as a block of the panel's own, such as a
    /// [`Badge`](crate::block::Badge) with an icon or a [`Text`](crate::block::Text) in a
    /// colour. Its captions aren't translated: a cell's value may be data.
    pub fn block(block: impl Into<Block>) -> Self {
        Self {
            shape: Shape::Block(Box::new(block.into())),
            ..Self::text("")
        }
    }

    /// The colour of a badge or an icon; for text, of the column's icon before it.
    #[must_use]
    pub const fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

/// What a kind knows when it shows a value: the reader's language, the panel's clock and time
/// zone, and the column's own asks. Its methods write values as the built-in kinds do.
#[derive(Clone, Copy)]
pub struct CellContext<'a> {
    pub(crate) lang: &'a str,
    pub(crate) i18n: &'a I18n,
    pub(crate) formats: &'a Formats,
    pub(crate) now: Timestamp,
    pub(crate) zone: &'a TimeZone,
    /// The column shows times to the second.
    pub(crate) seconds: bool,
    /// The column holds one of an enum's values.
    pub(crate) choices: bool,
}

impl CellContext<'_> {
    /// The reader's language, such as `en` or `uk`.
    pub const fn lang(&self) -> &str {
        self.lang
    }

    /// `text` in the reader's language, from the application's translations.
    pub fn text(&self, text: &str) -> String {
        self.i18n.get(self.lang, text, &[])
    }

    /// An amount of money in the currency's own decimals: `$2,061.50`.
    pub fn money(&self, amount: f64, currency: Currency) -> String {
        self.formats.money(amount, currency.code())
    }

    /// A number with this many decimals: `12,480`.
    pub fn number(&self, value: f64, decimals: u8) -> String {
        self.formats.number(value, decimals)
    }

    /// A date: `Jan 5, 2026`.
    pub fn date(&self, date: Date) -> String {
        self.formats.date(date)
    }

    /// A date and time, to the second when the column asks with `.with_seconds()`.
    pub fn date_time(&self, value: DateTime) -> String {
        self.formats.date_time(value, self.seconds)
    }

    /// A time of day, to the second when the column asks with `.with_seconds()`.
    pub fn time(&self, time: Time) -> String {
        self.formats.time(time, self.seconds)
    }

    /// How long ago a moment was: "3 hours ago".
    pub fn since(&self, moment: Timestamp) -> String {
        self.formats.since(moment, self.now)
    }

    /// The time zone the panel shows moments in.
    pub const fn zone(&self) -> &TimeZone {
        self.zone
    }

    /// The moment the page is drawn.
    pub const fn now(&self) -> Timestamp {
        self.now
    }
}

/// A kind of a column (`Item` is [`ColumnItem`](crate::table::ColumnItem)) or of a filter
/// ([`FilterItem`](crate::table::FilterItem)) of values of `T`: what `.kind(..)` takes after
/// either. Implemented for every [`ColumnKind`] and [`FilterKind`].
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't show or filter a value of `{T}`",
    label = "not a kind for this `{Item}` of `{T}`",
    note = "a column takes a kind that implements `ColumnKind<T>`, a filter one that implements `FilterKind<T>`, for the column's type `T`, such as `impl<T: navis::WholeNumber> FilterKind<T> for LowStock`; pick a kind for this column's type, or a column of a type the kind takes"
)]
pub trait KindOf<T, Item> {
    #[doc(hidden)]
    fn kept(self) -> Kept;
}

/// A kind as `.kind(..)` keeps it.
#[doc(hidden)]
pub struct Kept(pub(crate) KeptKind);

pub(crate) enum KeptKind {
    Column(Shows),
    Filter(Filters),
}

impl<K: ColumnKind<T>, T> KindOf<T, crate::table::ColumnItem> for K {
    fn kept(self) -> Kept {
        Kept(KeptKind::Column(Shows::new::<K, T>(self)))
    }
}

impl<K: FilterKind<T>, T> KindOf<T, crate::table::FilterItem> for K {
    fn kept(self) -> Kept {
        Kept(KeptKind::Filter(Filters::new::<K, T>(self)))
    }
}

/// A kind as a column keeps it, whatever the type it was checked against. Also what the
/// filters and downloads read of money, which they show as amounts.
#[derive(Clone)]
pub(crate) struct Shows {
    kind: Arc<dyn Any + Send + Sync>,
    show: fn(&dyn Any, &CellValue, &CellContext<'_>) -> CellContent,
    align: fn(&dyn Any) -> Align,
    /// The currency, and whether in its smallest unit.
    pub money: Option<(Currency, bool)>,
}

/// `kind`, a `K`, shows `value` as it does for a column of `T`.
fn show_as<K: ColumnKind<T>, T>(kind: &dyn Any, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
    kind.downcast_ref::<K>()
        .map_or_else(|| CellContent::text(value.plain()), |kind| kind.show(value, cx))
}

fn align_as<K: ColumnKind<T>, T>(kind: &dyn Any) -> Align {
    kind.downcast_ref::<K>().map_or(Align::Start, ColumnKind::<T>::align)
}

/// The currency a kind shows or edits money in, and whether it is kept in the smallest unit.
fn money_of(kind: &dyn Any) -> Option<(Currency, bool)> {
    kind.downcast_ref::<MoneyKind>()
        .map(|money| (money.currency, false))
        .or_else(|| {
            kind.downcast_ref::<MinorMoneyKind>()
                .map(|money| (money.currency, true))
        })
}

impl Shows {
    pub(crate) fn new<K: ColumnKind<T>, T>(kind: K) -> Self {
        let money = money_of(&kind);
        Self {
            kind: Arc::new(kind),
            show: show_as::<K, T>,
            align: align_as::<K, T>,
            money,
        }
    }

    pub(crate) fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        (self.show)(self.kind.as_ref(), value, cx)
    }

    pub(crate) fn align(&self) -> Align {
        (self.align)(self.kind.as_ref())
    }

    pub(crate) fn is_image(&self) -> bool {
        self.kind.is::<ImageKind>()
    }

    pub(crate) fn is_badge(&self) -> bool {
        self.kind.is::<BadgeKind>()
    }

    pub(crate) fn is_code(&self) -> bool {
        self.kind.is::<CodeKind>()
    }

    /// Changes the kind, when it is a picture: a definition does while it is built, before
    /// anything shares it.
    pub(crate) fn change_image(&mut self, change: impl FnOnce(ImageKind) -> ImageKind) {
        if let Some(image) = Arc::get_mut(&mut self.kind).and_then(|kind| kind.downcast_mut::<ImageKind>()) {
            *image = change(std::mem::take(image));
        }
    }
}

impl std::fmt::Debug for Shows {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Shows")
            .field("money", &self.money)
            .finish_non_exhaustive()
    }
}

/// Money in a currency: `$19.99`. `.money(Currency::USD)`.
#[derive(Clone, Copy, Debug)]
pub struct MoneyKind {
    currency: Currency,
}

impl MoneyKind {
    pub const fn new(currency: Currency) -> Self {
        Self { currency }
    }
}

impl<T: Numerical> ColumnKind<T> for MoneyKind {
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        CellContent::text(
            value
                .as_number()
                .map_or_else(|| value.plain(), |amount| cx.money(amount, self.currency)),
        )
    }

    fn align(&self) -> Align {
        Align::End
    }
}

/// Money kept in the currency's smallest unit, such as cents: `1999` shows as `$19.99`.
/// `.money_minor(Currency::USD)`.
#[derive(Clone, Copy, Debug)]
pub struct MinorMoneyKind {
    pub(crate) currency: Currency,
}

impl MinorMoneyKind {
    pub const fn new(currency: Currency) -> Self {
        Self { currency }
    }
}

impl<T: WholeNumber> ColumnKind<T> for MinorMoneyKind {
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        let digits = cx.formats.currency_digits(self.currency.code());
        CellContent::text(value.as_number().map_or_else(
            || value.plain(),
            |amount| cx.money(amount / 10f64.powi(digits as i32), self.currency),
        ))
    }

    fn align(&self) -> Align {
        Align::End
    }
}

/// A number with thousands separators and this many decimals. `.numeric(2)`.
#[derive(Clone, Copy, Debug)]
pub struct NumberKind {
    decimals: u8,
}

impl NumberKind {
    pub const fn new(decimals: u8) -> Self {
        Self { decimals }
    }
}

impl<T: Numerical> ColumnKind<T> for NumberKind {
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        CellContent::text(
            value
                .as_number()
                .map_or_else(|| value.plain(), |number| cx.number(number, self.decimals)),
        )
    }

    fn align(&self) -> Align {
        Align::End
    }
}

/// Only the date of a date or a moment. `.date()`.
#[derive(Clone, Copy, Debug)]
pub struct DateKind;

impl<T: Dated> ColumnKind<T> for DateKind {
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        CellContent::text(
            value
                .as_date_time(cx.zone)
                .map_or_else(|| value.plain(), |moment| cx.date(moment.date())),
        )
    }
}

/// The date and the time. `.date_time()`.
#[derive(Clone, Copy, Debug)]
pub struct DateTimeKind;

impl<T: Dated + Timed> ColumnKind<T> for DateTimeKind {
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        CellContent::text(
            value
                .as_date_time(cx.zone)
                .map_or_else(|| value.plain(), |moment| cx.date_time(moment)),
        )
    }
}

/// Only the time of day. `.time()`.
#[derive(Clone, Copy, Debug)]
pub struct TimeKind;

impl<T: Timed> ColumnKind<T> for TimeKind {
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        CellContent::text(match value {
            CellValue::Time(time) => cx.time(*time),
            other => other
                .as_date_time(cx.zone)
                .map_or_else(|| other.plain(), |moment| cx.time(moment.time())),
        })
    }
}

/// How long ago the moment was: "3 hours ago". `.since()`.
#[derive(Clone, Copy, Debug)]
pub struct SinceKind;

impl<T: Dated> ColumnKind<T> for SinceKind {
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        CellContent::text(
            value
                .as_moment()
                .map_or_else(|| value.plain(), |moment| cx.since(moment)),
        )
    }
}

/// The value as a badge coloured by the column's `.color_for(..)` or `.color_by(..)`: an enum's
/// in words, translated, and text as it is. `.badge()`.
#[derive(Clone, Copy, Debug)]
pub struct BadgeKind;

impl<T> ColumnKind<T> for BadgeKind {
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        let plain = value.plain();
        CellContent::badge(if is_text::<T>() && !cx.choices {
            plain
        } else {
            cx.text(&resource::words(&plain))
        })
    }
}

/// Whether `T` is text rather than an enum the database holds as text. By the type's name, as a
/// kind is given for any `T`, which a `TypeId` can't be asked of.
fn is_text<T>() -> bool {
    let name = std::any::type_name::<T>();
    name == std::any::type_name::<String>() || name == std::any::type_name::<Option<String>>()
}

/// Text in a fixed-width font, coloured by its language. `.code(CodeLanguage::Sql)`.
#[derive(Clone, Copy, Debug)]
pub struct CodeKind {
    language: CodeLanguage,
}

impl CodeKind {
    pub const fn new(language: CodeLanguage) -> Self {
        Self { language }
    }
}

impl<T: Textual> ColumnKind<T> for CodeKind {
    fn show(&self, value: &CellValue, _cx: &CellContext<'_>) -> CellContent {
        CellContent {
            shape: Shape::Code(self.language),
            ..CellContent::text(value.plain())
        }
    }
}

/// A stored picture, small and of one size; of several the first, and "+N". `.image()`.
#[derive(Clone, Debug, Default)]
pub struct ImageKind {
    disk: Option<String>,
    round: bool,
}

impl ImageKind {
    /// A picture with square corners, on the disk the form's file field of the column's name
    /// keeps files on, else on `public`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The disk its file is on.
    #[must_use]
    pub fn disk(mut self, name: impl Into<String>) -> Self {
        self.disk = Some(name.into());
        self
    }

    /// In a circle.
    #[must_use]
    pub const fn round(mut self) -> Self {
        self.round = true;
        self
    }
}

impl<T: FilePath> ColumnKind<T> for ImageKind {
    fn show(&self, value: &CellValue, _cx: &CellContext<'_>) -> CellContent {
        let mut paths = match value {
            CellValue::Json(json) => json
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|path| path.as_str().map(str::to_owned))
                .collect(),
            other => vec![other.plain()],
        };
        paths.retain(|path| !path.trim().is_empty());
        CellContent {
            shape: Shape::Picture {
                paths,
                disk: self.disk.clone(),
                round: self.round,
            },
            ..CellContent::text("")
        }
    }
}

/// A colour written as `#rgb` or `#rrggbb`, as a dot of it; any other text as it is.
/// `.swatch()`.
#[derive(Clone, Copy, Debug)]
pub struct SwatchKind;

impl<T: Textual> ColumnKind<T> for SwatchKind {
    fn show(&self, value: &CellValue, _cx: &CellContext<'_>) -> CellContent {
        let text = value.plain();
        // The text goes into a style, so nothing but a colour may.
        let is_color = text
            .strip_prefix('#')
            .is_some_and(|digits| matches!(digits.len(), 3 | 6) && digits.chars().all(|c| c.is_ascii_hexdigit()));
        CellContent {
            shape: if is_color { Shape::Swatch } else { Shape::Text },
            ..CellContent::text(text)
        }
    }
}

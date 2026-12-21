//! Field kinds: how a form's field is edited, what it starts with, and how what was sent is read.

use std::any::Any;
use std::sync::{Arc, LazyLock};

use laravel::time::Timestamp;
use laravel::time::civil::{self, Date};
use laravel::time::tz::TimeZone;

use super::{CellValue, MinorMoneyKind, MoneyKind, money_of};
use crate::block::Template;
use crate::format::Formats;
use crate::i18n::I18n;
use crate::value::{Monetary, Textual, WholeNumber};
use crate::{Currency, form};

/// How a form edits a field of `T`: the control it is edited with, what the control starts with,
/// and what was sent, as the input struct reads it.
///
/// `T` is the field's type, as the model or the input struct declares it: `impl<T:
/// navis::Numerical> FieldKind<T> for Slider` edits only fields of numbers, and on a field of
/// another type `.kind(Slider)` doesn't compile. The panel's own field kinds are kinds too:
/// [`TextareaKind`], [`MarkdownKind`], [`PasswordKind`], and [`MoneyKind`] and [`MinorMoneyKind`]
/// for money.
///
/// A kind never writes: what it reads goes to the application's input struct, whose rules say
/// what is accepted.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't edit a value of `{T}`",
    label = "not a field kind for a field of `{T}`",
    note = "a field kind edits the types its `impl FieldKind<T>` names, such as `impl<T: navis::Numerical> FieldKind<T> for Slider`; pick a kind for this field's type, or a field of a type the kind edits"
)]
pub trait FieldKind<T>: Send + Sync + 'static {
    /// The control the field is edited with.
    fn control(&self, cx: &FieldContext<'_>) -> Control;

    /// What the control starts with, from the record's value, for a record's form and a copy.
    /// The value as text by default.
    fn fill(&self, value: &CellValue, cx: &FieldContext<'_>) -> String {
        let _ = cx;
        value.plain()
    }

    /// What was sent, `sent`, as the input struct reads it: unchanged by default.
    /// [`Sent::invalid`] says it can't be read at all, such as "Not a weight"; the rules about
    /// what is allowed, such as required or at most, stay the input struct's.
    fn read(&self, sent: &str, cx: &FieldContext<'_>) -> Sent {
        let _ = cx;
        Sent::value(sent)
    }
}

/// What a field kind knows when it draws a control or reads what was sent: the field's name,
/// the reader's language and the panel's clock and time zone. Its methods write values as the
/// panel does.
#[derive(Clone, Copy)]
#[non_exhaustive]
pub struct FieldContext<'a> {
    pub(crate) name: &'a str,
    pub(crate) lang: &'a str,
    pub(crate) i18n: &'a I18n,
    pub(crate) formats: &'a Formats,
    pub(crate) zone: &'a TimeZone,
    pub(crate) now: Timestamp,
}

impl FieldContext<'_> {
    /// The field's name, as the form sends it.
    pub const fn name(&self) -> &str {
        self.name
    }

    /// The reader's language, such as `en` or `uk`.
    pub const fn lang(&self) -> &str {
        self.lang
    }

    /// `text` in the reader's language, from the application's translations.
    pub fn text(&self, text: &str) -> String {
        self.i18n.get(self.lang, text, &[])
    }

    /// A number with this many decimals: `12,480`.
    pub fn number(&self, value: f64, decimals: u8) -> String {
        self.formats.number(value, decimals)
    }

    /// A date: `Jan 5, 2026`.
    pub fn date(&self, date: Date) -> String {
        self.formats.date(date)
    }

    /// The reader's decimal separator: `.` in English, `,` in Ukrainian.
    pub fn decimal_separator(&self) -> char {
        self.formats.decimal_separator()
    }

    /// The time zone the panel shows moments in.
    pub const fn zone(&self) -> &TimeZone {
        self.zone
    }

    /// The moment the form is drawn or sent.
    pub const fn now(&self) -> Timestamp {
        self.now
    }
}

/// The control a field is edited with. The panel draws it, with the field's label, helper,
/// error and what was typed when the form comes back; a kind only says which and its settings.
///
/// ```
/// use navis::kind::{Control, InputType};
///
/// let stars = Control::input(InputType::Range).range(1.0, 5.0).step(1.0);
/// let weight = Control::text().decimal_keys().suffix("kg");
/// ```
#[derive(Clone, Debug)]
pub struct Control {
    pub(crate) shape: Drawn,
    pub(crate) prefix: Option<String>,
    pub(crate) suffix: Option<String>,
    pub(crate) step: Option<String>,
    pub(crate) min: Option<String>,
    pub(crate) max: Option<String>,
    pub(crate) decimal_keys: bool,
}

/// What a [`Control`] draws.
#[derive(Clone, Debug)]
pub(crate) enum Drawn {
    Text,
    Number,
    Textarea(u8),
    Checkbox,
    /// The values to pick, each with its label; `None` for the values of the field's enum.
    Select(Option<Vec<(String, String)>>),
    Date,
    Time,
    DateTime,
    Password,
    Input(InputType),
    Markdown,
    /// A template of the kind's own, with what it is drawn from.
    Template(serde_json::Map<String, serde_json::Value>),
}

impl Drawn {
    /// The name the form's template knows it by.
    pub(crate) const fn name(&self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Number => "number",
            Self::Textarea(_) => "textarea",
            Self::Checkbox => "checkbox",
            Self::Select(_) => "select",
            Self::Date => "date",
            Self::Time => "time",
            Self::DateTime => "datetime-local",
            Self::Password => "password",
            Self::Input(kind) => kind.name(),
            Self::Markdown => "markdown",
            Self::Template(_) => "template",
        }
    }
}

/// A browser's own box of a kind, for [`Control::input`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InputType {
    /// A colour, picked with the browser's picker; sent as `#rrggbb`.
    Color,
    Email,
    Url,
    /// A phone number.
    Tel,
    /// A slider between the [`range`](Control::range)'s ends.
    Range,
}

impl InputType {
    const fn name(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Email => "email",
            Self::Url => "url",
            Self::Tel => "tel",
            Self::Range => "range",
        }
    }
}

impl Control {
    pub(crate) const fn of(shape: Drawn) -> Self {
        Self {
            shape,
            prefix: None,
            suffix: None,
            step: None,
            min: None,
            max: None,
            decimal_keys: false,
        }
    }

    /// A box of one line of text.
    pub const fn text() -> Self {
        Self::of(Drawn::Text)
    }

    /// A box for a number.
    pub const fn number() -> Self {
        Self::of(Drawn::Number)
    }

    /// A box of `rows` lines that grows with its text.
    pub const fn textarea(rows: u8) -> Self {
        Self::of(Drawn::Textarea(rows))
    }

    /// A switch, on or off; it sends `1` or `0`.
    pub const fn checkbox() -> Self {
        Self::of(Drawn::Checkbox)
    }

    /// One of these values, as the form sends each and its label; a select with search when
    /// there are many.
    pub fn select<V: Into<String>, L: Into<String>>(choices: impl IntoIterator<Item = (V, L)>) -> Self {
        Self::of(Drawn::Select(Some(
            choices
                .into_iter()
                .map(|(value, label)| (value.into(), label.into()))
                .collect(),
        )))
    }

    /// A date, typed or picked in the calendar beside it; sent as `2026-01-05`.
    pub const fn date() -> Self {
        Self::of(Drawn::Date)
    }

    /// A time of day; sent as `14:30`.
    pub const fn time() -> Self {
        Self::of(Drawn::Time)
    }

    /// A date and a time; sent as `2026-01-05T14:30`.
    pub const fn date_time() -> Self {
        Self::of(Drawn::DateTime)
    }

    /// A password: never filled, and its box hides what is typed.
    pub const fn password() -> Self {
        Self::of(Drawn::Password)
    }

    /// One of the browser's own boxes, such as a colour picker or a slider.
    pub const fn input(kind: InputType) -> Self {
        Self::of(Drawn::Input(kind))
    }

    /// A control of the kind's own, drawn by a template. The panel gives the template `field`, with
    /// its `name`, `id`, `value`, `label`, `required` and `invalid`; the template writes the element
    /// that sends the value, with that name and id:
    ///
    /// ```html
    /// <input class="stars" type="number" min="1" max="5" name="{{ field.name }}" id="{{ field.id }}" value="{{ field.value }}">
    /// ```
    ///
    /// The label, the helper and the error are still the panel's. A script loads and starts as
    /// [`Template`] says. In the rows of a list, and in a table's cell, the field is a box of text.
    pub fn template(template: Template) -> Self {
        Self::of(Drawn::Template(template.into_props()))
    }

    /// Text before what is typed, inside the box, such as a currency's sign.
    #[must_use]
    pub fn prefix(mut self, text: impl Into<String>) -> Self {
        self.prefix = Some(text.into()).filter(|text| !text.is_empty());
        self
    }

    /// Text after what is typed, inside the box, such as a unit.
    #[must_use]
    pub fn suffix(mut self, text: impl Into<String>) -> Self {
        self.suffix = Some(text.into()).filter(|text| !text.is_empty());
        self
    }

    /// The step of a number's box or a slider: `1.0` for whole numbers, `0.5` for halves.
    #[must_use]
    pub fn step(mut self, step: f64) -> Self {
        self.step = Some(step.to_string());
        self
    }

    /// The smallest and the largest value of a number's box or a slider. The browser keeps to
    /// them; the input struct's rules decide what is accepted.
    #[must_use]
    pub fn range(mut self, min: f64, max: f64) -> Self {
        self.min = Some(min.to_string());
        self.max = Some(max.to_string());
        self
    }

    /// An amount typed as people write it, `1 234,50`: a phone shows the keys for numbers with
    /// a decimal point, and the browser doesn't offer what was typed before.
    #[must_use]
    pub const fn decimal_keys(mut self) -> Self {
        self.decimal_keys = true;
        self
    }

    /// The markdown editor, with its buttons and preview.
    pub(crate) const fn markdown() -> Self {
        Self::of(Drawn::Markdown)
    }
}

/// What a field kind read from what was sent: the value the input struct gets, nothing, or
/// that it can't be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent(pub(crate) Reading);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    Value(String),
    LeftOut,
    Invalid(String),
}

impl Sent {
    /// The input struct gets `value`: text, which it reads as its field's type.
    pub fn value(value: impl Into<String>) -> Self {
        Self(Reading::Value(value.into()))
    }

    /// The input struct gets nothing for the field, as if it wasn't sent.
    pub const fn left_out() -> Self {
        Self(Reading::LeftOut)
    }

    /// What was sent can't be read: the form comes back with `message` under the field, in the
    /// reader's language (`cx.text(..)`), and with what was typed.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self(Reading::Invalid(message.into()))
    }
}

/// A field kind as a form keeps it, whatever the type it was checked against.
#[derive(Clone)]
pub(crate) struct Fills {
    kind: Arc<dyn Any + Send + Sync>,
    control: fn(&dyn Any, &FieldContext<'_>) -> Control,
    fill: fn(&dyn Any, &CellValue, &FieldContext<'_>) -> String,
    read: fn(&dyn Any, &str, &FieldContext<'_>) -> Sent,
    /// The currency, and whether in its smallest unit: a column of the field shows it so.
    pub money: Option<(Currency, bool)>,
    /// The markdown editor, which takes the form's whole width.
    pub markdown: bool,
    /// A password's box, which the form never fills in: [`PasswordKind`].
    pub password: bool,
}

fn control_as<K: FieldKind<T>, T>(kind: &dyn Any, cx: &FieldContext<'_>) -> Control {
    kind.downcast_ref::<K>()
        .map_or_else(Control::text, |kind| kind.control(cx))
}

fn fill_as<K: FieldKind<T>, T>(kind: &dyn Any, value: &CellValue, cx: &FieldContext<'_>) -> String {
    kind.downcast_ref::<K>()
        .map_or_else(|| value.plain(), |kind| kind.fill(value, cx))
}

fn read_as<K: FieldKind<T>, T>(kind: &dyn Any, sent: &str, cx: &FieldContext<'_>) -> Sent {
    kind.downcast_ref::<K>()
        .map_or_else(|| Sent::value(sent), |kind| kind.read(sent, cx))
}

impl Fills {
    pub(crate) fn new<K: FieldKind<T>, T>(kind: K) -> Self {
        let money = money_of(&kind);
        let markdown = (&kind as &dyn Any).is::<MarkdownKind>();
        let password = (&kind as &dyn Any).is::<PasswordKind>();
        Self {
            kind: Arc::new(kind),
            control: control_as::<K, T>,
            fill: fill_as::<K, T>,
            read: read_as::<K, T>,
            money,
            markdown,
            password,
        }
    }

    pub(crate) fn control(&self, cx: &FieldContext<'_>) -> Control {
        (self.control)(self.kind.as_ref(), cx)
    }

    /// The name of the control it draws, as the form's template knows it. Which control it is
    /// doesn't follow the reader, so the panel's texts in English will do.
    pub(crate) fn name(&self) -> &'static str {
        static ENGLISH: LazyLock<I18n> =
            LazyLock::new(|| I18n::new(&[], &[]).unwrap_or_else(|error| panic!("Navis: {error}")));
        let cx = FieldContext {
            name: "",
            lang: "en",
            i18n: &ENGLISH,
            formats: &Formats::new("en"),
            zone: &TimeZone::UTC,
            now: Timestamp::now(),
        };
        self.control(&cx).shape.name()
    }

    pub(crate) fn fill(&self, value: &CellValue, cx: &FieldContext<'_>) -> String {
        (self.fill)(self.kind.as_ref(), value, cx)
    }

    pub(crate) fn read(&self, sent: &str, cx: &FieldContext<'_>) -> Sent {
        (self.read)(self.kind.as_ref(), sent, cx)
    }
}

impl std::fmt::Debug for Fills {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Fills")
            .field("money", &self.money)
            .finish_non_exhaustive()
    }
}

/// Text in a box of several lines that grows with it. `.textarea()`.
#[derive(Clone, Copy, Debug)]
pub struct TextareaKind {
    rows: u8,
}

impl TextareaKind {
    /// A box of `rows` lines to start with.
    pub const fn new(rows: u8) -> Self {
        Self { rows }
    }
}

impl<T: Textual> FieldKind<T> for TextareaKind {
    fn control(&self, _: &FieldContext<'_>) -> Control {
        Control::textarea(self.rows)
    }
}

/// Markdown, with buttons for its marks, their keys and a preview; the field takes the form's
/// whole width. `.markdown()`.
#[derive(Clone, Copy, Debug)]
pub struct MarkdownKind;

impl<T: Textual> FieldKind<T> for MarkdownKind {
    fn control(&self, _: &FieldContext<'_>) -> Control {
        Control::markdown()
    }
}

/// A password: its box hides what is typed, and a record's form never shows the one kept.
#[derive(Clone, Copy, Debug)]
pub struct PasswordKind;

impl<T: Textual> FieldKind<T> for PasswordKind {
    fn control(&self, _: &FieldContext<'_>) -> Control {
        Control::password()
    }

    fn fill(&self, _: &CellValue, _: &FieldContext<'_>) -> String {
        String::new()
    }
}

/// Money is typed as people write it (`1 234,50`), with the currency beside the box, and read
/// in the field's units; an amount that can't be read goes on as typed, for the input struct's
/// rules to say so.
fn money_control(currency: Currency, cx: &FieldContext<'_>) -> Control {
    let (before, after) = cx.formats.currency_affixes(currency.code());
    Control::text().decimal_keys().prefix(before).suffix(after)
}

impl<T: Monetary> FieldKind<T> for MoneyKind {
    fn control(&self, cx: &FieldContext<'_>) -> Control {
        money_control(self.currency, cx)
    }

    /// 19.99 as `19,99` in Ukrainian.
    fn fill(&self, value: &CellValue, cx: &FieldContext<'_>) -> String {
        match value {
            CellValue::Integer(_) | CellValue::Number(_) | CellValue::Text(_) => {
                form::whole_as_shown(&value.plain(), self.currency, cx.formats)
            }
            other => other.plain(),
        }
    }

    fn read(&self, sent: &str, cx: &FieldContext<'_>) -> Sent {
        let digits = cx.formats.currency_digits(self.currency.code());
        let typed = form::without_groups(sent, digits, cx.decimal_separator());
        Sent::value(form::in_smallest_units(&typed, digits).map_or_else(
            || sent.to_owned(),
            |amount| form::in_whole_units(i128::from(amount), digits),
        ))
    }
}

impl<T: WholeNumber> FieldKind<T> for MinorMoneyKind {
    fn control(&self, cx: &FieldContext<'_>) -> Control {
        money_control(self.currency, cx)
    }

    /// 1999 cents as `19.99`, or `19,99`.
    fn fill(&self, value: &CellValue, cx: &FieldContext<'_>) -> String {
        match value {
            CellValue::Integer(amount) => form::minor_as_shown(*amount, self.currency, cx.formats),
            other => other.plain(),
        }
    }

    fn read(&self, sent: &str, cx: &FieldContext<'_>) -> Sent {
        let digits = cx.formats.currency_digits(self.currency.code());
        let typed = form::without_groups(sent, digits, cx.decimal_separator());
        Sent::value(
            form::in_smallest_units(&typed, digits).map_or_else(|| sent.to_owned(), |amount| amount.to_string()),
        )
    }
}

/// The kind a field takes by the type of its value, unless it names one.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ByType {
    Text,
    Password,
    WholeNumber,
    /// A number with a fraction: any step.
    Number,
    Checkbox,
    /// One of the values of the field's enum.
    Select,
    Date,
    Time,
    /// A date and a time on no clock.
    DateTime,
    /// A moment in time, typed on the panel's clock.
    Moment,
}

impl<T> FieldKind<T> for ByType {
    fn control(&self, _: &FieldContext<'_>) -> Control {
        match self {
            Self::Text => Control::text(),
            Self::Password => Control::password(),
            Self::WholeNumber => Control::number(),
            Self::Number => Control {
                step: Some("any".to_owned()),
                ..Control::number()
            },
            Self::Checkbox => Control::checkbox(),
            Self::Select => Control::of(Drawn::Select(None)),
            Self::Date => Control::date(),
            Self::Time => Control::time(),
            Self::DateTime | Self::Moment => Control::date_time(),
        }
    }

    /// As the browser's controls take them: `1` or `0` for a box to tick, dates and times to
    /// the minute, a moment on the panel's clock.
    fn fill(&self, value: &CellValue, cx: &FieldContext<'_>) -> String {
        match (self, value) {
            (Self::Password, _) => String::new(),
            (_, CellValue::Boolean(flag)) => if *flag { "1" } else { "0" }.to_owned(),
            (_, CellValue::Moment(moment)) => cx.zone.to_datetime(*moment).strftime(form::LOCAL).to_string(),
            (_, CellValue::DateTime(moment)) => moment.strftime(form::LOCAL).to_string(),
            (_, CellValue::Time(time)) => time.strftime("%H:%M").to_string(),
            (_, value) => value.plain(),
        }
    }

    /// A moment written on the panel's clock without a zone, as the browser's control writes it
    /// (`2026-12-04T10:30`), as a moment in time (`2026-12-04T08:30:00Z` on Kyiv's winter
    /// clock). Anything else, such as a value with its own zone, goes on as it is.
    fn read(&self, sent: &str, cx: &FieldContext<'_>) -> Sent {
        if let Self::Moment = self
            && let Ok(local) = sent.parse::<civil::DateTime>()
            && let Ok(moment) = cx.zone.to_timestamp(local)
        {
            return Sent::value(moment.to_string());
        }
        Sent::value(sent)
    }
}

/// The kind a field of `shape` takes by its type, named `name`: none for a field the form draws
/// in its own way, such as files and lists.
pub(crate) fn by_type(name: &str, shape: &crate::form::probe::ValueShape) -> Option<Fills> {
    use crate::form::probe::ValueShape as Shape;
    let kind = match shape {
        Shape::Text if name.ends_with("password") => ByType::Password,
        Shape::Text => ByType::Text,
        Shape::Password => ByType::Password,
        Shape::Integer => ByType::WholeNumber,
        Shape::Number => ByType::Number,
        Shape::Boolean => ByType::Checkbox,
        Shape::Choice(_) => ByType::Select,
        Shape::Date => ByType::Date,
        Shape::Time => ByType::Time,
        Shape::DateTime => ByType::DateTime,
        Shape::Moment => ByType::Moment,
        Shape::File | Shape::List(_) | Shape::Map(_) | Shape::Group(_) | Shape::Other => return None,
    };
    Some(Fills::new::<_, ()>(kind))
}

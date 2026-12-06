//! A resource's table: which columns it shows and how.
//!
//! A table starts with a column for every column of the model. Naming columns with
//! [`Table::column`] replaces that with the named ones, in the order they are named; the methods
//! that follow a column change it:
//!
//! ```ignore
//! fn table(table: Table<Product>) -> Table<Product> {
//!     table
//!         .column(Product::name).searchable().sortable()
//!         .column(Product::price_cents).label("Price").money_minor(Currency::USD).sortable()
//!         .column(Product::status).badge().color("active", Color::Success)
//! }
//! ```

pub(crate) mod cell;
pub(crate) mod columns;
pub(crate) mod export;
pub(crate) mod filter;
pub(crate) mod list;

use std::sync::Arc;
use std::time::Duration;

use laravel::db::Value;
use laravel::model::{Column, Model};

use crate::Currency;
use crate::icon::Icon;

/// Text worked out from a row, such as a description or an address.
pub(crate) type RowText<M> = Arc<dyn Fn(&M) -> String + Send + Sync>;

/// Where a column's value comes from.
pub(crate) enum Read<M> {
    /// A column of the model.
    Field(for<'a> fn(&'a M) -> Value<'a>),
    /// Worked out from the row; never searched or sorted by, as the database doesn't hold it.
    Computed(Arc<dyn Fn(&M) -> Value<'static> + Send + Sync>),
}

impl<M> Clone for Read<M> {
    fn clone(&self) -> Self {
        match self {
            Self::Field(read) => Self::Field(*read),
            Self::Computed(read) => Self::Computed(Arc::clone(read)),
        }
    }
}

impl<M> Read<M> {
    pub(crate) fn value<'a>(&self, model: &'a M) -> Value<'a> {
        match self {
            Self::Field(read) => read(model),
            Self::Computed(read) => read(model),
        }
    }
}

/// A colour from the panel's palette.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Color {
    /// Neutral.
    #[default]
    Gray,
    /// The panel's accent colour.
    Primary,
    /// Good: active, paid, published.
    Success,
    /// Needs attention: pending, low stock.
    Warning,
    /// Bad: failed, cancelled, out of stock.
    Danger,
    /// Informational.
    Info,
}

impl Color {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Gray => "gray",
            Self::Primary => "primary",
            Self::Success => "success",
            Self::Warning => "warning",
            Self::Danger => "danger",
            Self::Info => "info",
        }
    }
}

/// Where a column's text sits in its cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Align {
    /// Left in left-to-right languages.
    Start,
    /// Centred.
    Center,
    /// Right in left-to-right languages. Numbers and money sit here unless told otherwise.
    End,
}

impl Align {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
        }
    }
}

/// Which way a column is sorted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Smallest first.
    Ascending,
    /// Largest first.
    Descending,
}

/// How a column shows its value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Show {
    /// By the value's type: text as text, a boolean as an icon, a moment as a date and time.
    Auto,
    Badge,
    /// Money in a currency; `minor` when the column holds cents.
    Money {
        currency: Currency,
        minor: bool,
    },
    /// A number with thousands separators and this many decimals.
    Number {
        decimals: u8,
    },
    Date,
    DateTime,
    Time,
    /// "3 hours ago".
    Since,
}

/// One column of a table.
pub(crate) struct ColumnSpec<M> {
    /// The column's name in the database, which is also its name in the address bar.
    pub name: &'static str,
    pub label: Option<String>,
    pub read: Read<M>,
    pub show: Show,
    /// A badge's colour for each value, as the value's text.
    pub colors: Vec<(String, Color)>,
    /// `None` leaves it to the value's type: text and whole numbers are searched.
    pub searchable: Option<bool>,
    pub sortable: Option<bool>,
    pub copyable: bool,
    pub align: Option<Align>,
    /// The most characters shown; the rest becomes "…".
    pub limit: Option<usize>,
    /// What an empty value shows as.
    pub placeholder: Option<String>,
    /// Whether users may hide the column, and whether it starts hidden.
    pub toggle: Toggle,
    /// The group the column belongs to, by its place in [`Table::groups`].
    pub group: Option<usize>,
    /// A second, quieter line under the value.
    pub description: Option<RowText<M>>,
    /// Where the value leads, and whether in a new tab.
    pub url: Option<RowText<M>>,
    pub new_tab: bool,
    /// Shown when the pointer rests on the value.
    pub tooltip: Option<RowText<M>>,
    /// The icon before the value, and the icons of particular values, as the value's text.
    pub icon: Option<Icon>,
    pub icons: Vec<(String, Icon)>,
    /// The enum's values, as stored, when the column holds one of them: it shows them in words,
    /// as forms and filters do, and a search finds them by those words.
    pub choices: Option<Vec<&'static str>>,
}

/// The icons and badge colours a column gives some of its values, as the values' text. A
/// select of an enum's values, in a form or a filter, draws them beside the values of the
/// column of the same name.
#[derive(Clone, Debug, Default)]
pub(crate) struct Marks {
    pub icons: Vec<(String, Icon)>,
    pub colors: Vec<(String, Color)>,
}

impl Marks {
    /// The value's icon, as SVG.
    pub(crate) fn icon(&self, value: &str) -> Option<String> {
        self.icons
            .iter()
            .find(|(text, _)| text == value)
            .map(|(_, icon)| icon.svg("nv-icon"))
    }

    /// The value's colour, as the stylesheet names it.
    pub(crate) fn color(&self, value: &str) -> Option<&'static str> {
        self.colors
            .iter()
            .find(|(text, _)| text == value)
            .map(|(_, color)| color.as_str())
    }
}

/// Whether users may hide a column in the column manager.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Toggle {
    /// Always shown.
    #[default]
    Fixed,
    /// Shown until the user hides it.
    Shown,
    /// Hidden until the user shows it.
    Hidden,
}

impl<M> ColumnSpec<M> {
    pub(crate) const fn is_computed(&self) -> bool {
        matches!(self.read, Read::Computed(_))
    }

    /// The icons and colours of the column's values, which a select of the same name borrows.
    pub(crate) fn marks(&self) -> Marks {
        Marks {
            icons: self.icons.clone(),
            colors: self.colors.clone(),
        }
    }

    fn new(name: &'static str, read: Read<M>) -> Self {
        Self {
            name,
            label: None,
            read,
            show: Show::Auto,
            colors: Vec::new(),
            searchable: None,
            sortable: None,
            copyable: false,
            align: None,
            limit: None,
            placeholder: None,
            toggle: Toggle::Fixed,
            group: None,
            description: None,
            url: None,
            new_tab: false,
            tooltip: None,
            icon: None,
            icons: Vec::new(),
            choices: None,
        }
    }
}

/// When an input that searches as the user types sends what they typed. Enter sends it in every
/// case.
///
/// ```ignore
/// table.search_on(Trigger::Enter)
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Trigger {
    /// As the user types, once they pause for the debounce ([`Panel::debounce`](crate::Panel::debounce)).
    #[default]
    Typing,
    /// Only on Enter.
    Enter,
    /// When the input loses the focus with a changed value, and on Enter.
    Blur,
}

/// The `hx-trigger` events of typing in a box, sent once typing pauses for `debounce`.
pub(crate) fn typing(debounce: Duration) -> String {
    if debounce.is_zero() {
        return "input changed".to_owned();
    }
    format!("input changed delay:{}ms", debounce.as_millis())
}

/// The `hx-trigger` event of a box's committed value, on Enter or when it loses the focus. It
/// waits a tick: Enter also sends the box's form, at once, and htmx keeps one waiting send per
/// element, so the form's send takes its place and Enter sends one request, not two.
pub(crate) const COMMITTED: &str = "change delay:1ms";

impl Trigger {
    /// What, besides Enter, makes the table's search form send itself, as `hx-trigger` events
    /// of its search box; `None` when only Enter does. The form owns every trigger, so Enter's
    /// send takes the place of one still waiting for a pause in typing.
    pub(crate) fn search(self, debounce: Duration) -> Option<String> {
        match self {
            Self::Typing => Some(typing(debounce)),
            Self::Enter => None,
            Self::Blur => Some(COMMITTED.to_owned()),
        }
    }
}

/// The definition of a resource's table. See the [module](self) for how it is written.
pub struct Table<M: Model> {
    /// A column for every column of the model.
    generated: Vec<ColumnSpec<M>>,
    /// The columns the resource named; when there are none the generated ones are shown.
    named: Vec<ColumnSpec<M>>,
    pub(crate) per_page: u64,
    pub(crate) default_sort: Option<(&'static str, Direction)>,
    /// Whether the table counts its rows to show page numbers and a total.
    pub(crate) counted: bool,
    /// The headings over groups of columns, as given.
    pub(crate) groups: Vec<String>,
    /// Whether users may put the columns in their own order.
    pub(crate) reorderable: bool,
    /// Where a click on a row leads, instead of the row's form.
    pub(crate) row_url: Option<RowText<M>>,
    pub(crate) filters: Vec<filter::FilterSpec>,
    /// How long typing pauses before a search; the panel's when not set.
    pub(crate) search_debounce: Option<Duration>,
    pub(crate) search_on: Trigger,
    /// Whether users may download the table as CSV.
    pub(crate) export: bool,
}

impl<M: Model> Table<M> {
    /// The table generated from the model.
    pub(crate) fn generated() -> Self {
        Self {
            generated: M::META
                .columns
                .iter()
                .map(|field| ColumnSpec::new(field.name, Read::Field(field.value)))
                .collect(),
            named: Vec::new(),
            per_page: 25,
            default_sort: None,
            counted: true,
            groups: Vec::new(),
            reorderable: false,
            row_url: None,
            filters: Vec::new(),
            search_debounce: None,
            search_on: Trigger::Typing,
            export: false,
        }
    }

    /// Whether the resource named its columns, so each of them shows whatever the model hides
    /// from JSON.
    pub(crate) fn is_named(&self) -> bool {
        !self.named.is_empty()
    }

    /// The columns to show.
    pub(crate) fn columns(&self) -> &[ColumnSpec<M>] {
        if self.named.is_empty() {
            &self.generated
        } else {
            &self.named
        }
    }

    /// Marks the columns that hold one of an enum's values, with the values: those the table
    /// filters by such values and those in `choices`, the form's fields of an enum.
    pub(crate) fn mark_choices(mut self, choices: &[(&str, Vec<&'static str>)]) -> Self {
        let enums: Vec<(&str, Vec<&'static str>)> = self
            .filters
            .iter()
            .filter_map(|filter| match &filter.kind {
                filter::FilterKind::Choice(values) => Some((filter.name, values.clone())),
                _ => None,
            })
            .chain(choices.iter().cloned())
            .collect();
        for column in self.generated.iter_mut().chain(self.named.iter_mut()) {
            if column.is_computed() {
                continue;
            }
            column.choices = enums
                .iter()
                .find(|(name, _)| *name == column.name)
                .map(|(_, values)| values.clone());
        }
        self
    }

    /// Shows a column of the model. The methods that follow change this column.
    ///
    /// # Panics
    ///
    /// When the column is named twice.
    #[must_use]
    pub fn column<T>(mut self, column: Column<M, T>) -> Self {
        let name = column.name();
        assert!(
            self.named.iter().all(|named| named.name != name),
            "Navis: the table of `{}` names the column `{name}` twice",
            M::META.name
        );
        let at = self.generated.iter().position(|generated| generated.name == name);
        let Some(at) = at else {
            panic!("Navis: `{}` has no column `{name}`", M::META.name);
        };
        let field = &M::META.columns[at];
        self.named.push(ColumnSpec::new(field.name, Read::Field(field.value)));
        self
    }

    /// Shows a value worked out from the row rather than read from a column, such as a total
    /// or a name put together; text, a number, a flag, a date or an `Option` of one. The
    /// options that show values apply to it as to any column, but it can't be searched or
    /// sorted by: the database doesn't hold it.
    ///
    /// ```ignore
    /// table.computed("value", |product: &Product| product.price_cents * i64::from(product.stock))
    ///     .label("Stock value")
    ///     .money_minor(Currency::USD)
    /// ```
    ///
    /// # Panics
    ///
    /// When the name is taken by another column of the table.
    #[must_use]
    pub fn computed<V>(mut self, name: &'static str, value: impl Fn(&M) -> V + Send + Sync + 'static) -> Self
    where
        V: Into<Value<'static>>,
    {
        assert!(
            self.named.iter().all(|named| named.name != name)
                && self.generated.iter().all(|generated| generated.name != name),
            "Navis: the table of `{}` names the column `{name}` twice",
            M::META.name
        );
        let read: Arc<dyn Fn(&M) -> Value<'static> + Send + Sync> = Arc::new(move |model| value(model).into());
        self.named.push(ColumnSpec::new(name, Read::Computed(read)));
        self
    }

    /// The column being described: the last one named.
    fn last(&mut self) -> &mut ColumnSpec<M> {
        let model = M::META.name;
        self.named
            .last_mut()
            .unwrap_or_else(|| panic!("Navis: the table of `{model}` sets a column option before naming a column"))
    }

    /// Stops at start when the column being described is computed, so can't be `done`.
    fn stored(&mut self, done: &str) {
        let model = M::META.name;
        let column = self.last();
        assert!(
            !column.is_computed(),
            "Navis: the computed column `{}` of the table of `{model}` can't be {done}: the database doesn't hold it",
            column.name
        );
    }

    fn show(mut self, show: Show) -> Self {
        self.last().show = show;
        self
    }

    /// The column's heading. Without it the heading is the column's name in words.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.last().label = Some(label.into());
        self
    }

    /// Lets the table's search look in this column.
    ///
    /// # Panics
    ///
    /// On a [computed](Self::computed) column.
    #[must_use]
    pub fn searchable(mut self) -> Self {
        self.stored("searched");
        self.last().searchable = Some(true);
        self
    }

    /// Lets the table be sorted by this column.
    ///
    /// # Panics
    ///
    /// On a [computed](Self::computed) column.
    #[must_use]
    pub fn sortable(mut self) -> Self {
        self.stored("sorted by");
        self.last().sortable = Some(true);
        self
    }

    /// Adds a button that copies the cell's value.
    #[must_use]
    pub fn copyable(mut self) -> Self {
        self.last().copyable = true;
        self
    }

    /// Shows the value as a badge. Give its colours with [`color`](Self::color).
    #[must_use]
    pub fn badge(self) -> Self {
        self.show(Show::Badge)
    }

    /// The badge's colour for a value: `.color("active", Color::Success)`, or with the model's
    /// enum, `.color(Status::Active, Color::Success)`. In an enum's column without a badge it
    /// colours the value's icon.
    ///
    /// # Panics
    ///
    /// When the value doesn't serialize to text or a number.
    #[must_use]
    pub fn color(mut self, value: impl serde::Serialize, color: Color) -> Self {
        let text = value_text(value);
        self.last().colors.push((text, color));
        self
    }

    /// Shows the value as money in `currency`, such as [`Currency::USD`].
    #[must_use]
    pub fn money(self, currency: Currency) -> Self {
        self.show(Show::Money { currency, minor: false })
    }

    /// Money kept in the currency's smallest unit, such as cents: `1999` shows as `$19.99`.
    #[must_use]
    pub fn money_minor(self, currency: Currency) -> Self {
        self.show(Show::Money { currency, minor: true })
    }

    /// Shows a number with thousands separators and `decimals` digits after the decimal point.
    #[must_use]
    pub fn numeric(self, decimals: u8) -> Self {
        self.show(Show::Number { decimals })
    }

    /// Shows only the date of a date or a moment.
    #[must_use]
    pub fn date(self) -> Self {
        self.show(Show::Date)
    }

    /// Shows the date and the time.
    #[must_use]
    pub fn date_time(self) -> Self {
        self.show(Show::DateTime)
    }

    /// Shows only the time of day.
    #[must_use]
    pub fn time(self) -> Self {
        self.show(Show::Time)
    }

    /// Shows how long ago the moment was: "3 hours ago".
    #[must_use]
    pub fn since(self) -> Self {
        self.show(Show::Since)
    }

    /// Where the text sits in the cell.
    #[must_use]
    pub fn align(mut self, align: Align) -> Self {
        self.last().align = Some(align);
        self
    }

    /// Shows at most `characters` characters of a long text.
    #[must_use]
    pub fn limit(mut self, characters: usize) -> Self {
        self.last().limit = Some(characters);
        self
    }

    /// What an empty value shows as, translated as the panel's other texts are. A dash by
    /// default.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.last().placeholder = Some(text.into());
        self
    }

    /// A second, quieter line under the value, worked out from the row:
    /// `.description(|product: &Product| product.sku.clone())`.
    #[must_use]
    pub fn description(mut self, text: impl Fn(&M) -> String + Send + Sync + 'static) -> Self {
        self.last().description = Some(Arc::new(text));
        self
    }

    /// Makes the value a link to the address worked out from the row.
    #[must_use]
    pub fn url(mut self, address: impl Fn(&M) -> String + Send + Sync + 'static) -> Self {
        self.last().url = Some(Arc::new(address));
        self
    }

    /// Opens the column's [link](Self::url) in a new tab.
    #[must_use]
    pub fn open_in_new_tab(mut self) -> Self {
        self.last().new_tab = true;
        self
    }

    /// Text shown when the pointer rests on the value, worked out from the row.
    #[must_use]
    pub fn tooltip(mut self, text: impl Fn(&M) -> String + Send + Sync + 'static) -> Self {
        self.last().tooltip = Some(Arc::new(text));
        self
    }

    /// An icon before every value of the column.
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self {
        self.last().icon = Some(icon);
        self
    }

    /// The icon before one value, given as for [`color`](Self::color):
    /// `.icon_for(Status::Draft, Icon::Pencil)`. Other values show [`icon`](Self::icon), if any.
    ///
    /// # Panics
    ///
    /// When the value doesn't serialize to text or a number.
    #[must_use]
    pub fn icon_for(mut self, value: impl serde::Serialize, icon: Icon) -> Self {
        let text = value_text(value);
        self.last().icons.push((text, icon));
        self
    }

    /// Lets users hide the column in the column manager.
    #[must_use]
    pub fn toggleable(mut self) -> Self {
        self.last().toggle = Toggle::Shown;
        self
    }

    /// Hides the column until a user shows it in the column manager: for details that only some
    /// people need.
    #[must_use]
    pub fn hidden_by_default(mut self) -> Self {
        self.last().toggle = Toggle::Hidden;
        self
    }

    /// Puts the columns `columns` names under one heading, which users may also hide and move
    /// as one in the column manager:
    ///
    /// ```ignore
    /// table
    ///     .column(Product::name)
    ///     .group("Stock", |group| group.column(Product::stock).column(Product::reserved))
    /// ```
    ///
    /// # Panics
    ///
    /// When a group is put inside another, or names no column.
    #[must_use]
    pub fn group(mut self, heading: impl Into<String>, columns: impl FnOnce(Self) -> Self) -> Self {
        let heading = heading.into();
        let model = M::META.name;
        let from = self.named.len();
        let group = self.groups.len();
        self.groups.push(heading.clone());
        let mut table = columns(self);
        assert!(
            table.named.len() > from,
            "Navis: the group `{heading}` of the table of `{model}` names no column"
        );
        for column in &mut table.named[from..] {
            assert!(
                column.group.is_none(),
                "Navis: the table of `{model}` puts a group inside the group `{heading}`"
            );
            column.group = Some(group);
        }
        table
    }

    /// Lets users narrow the rows by this column of the model, with what its type asks for: any
    /// of an enum's values, yes or no, a range of dates or of numbers, or words in a text. The
    /// filter takes its heading and its money from the table's column of the same name, if the
    /// table shows one.
    ///
    /// ```ignore
    /// table.filter(Product::status).filter(Product::released_on).filter(Product::price_cents)
    /// ```
    ///
    /// # Panics
    ///
    /// When the column holds a kind of value no filter is made for, such as a list, or is
    /// filtered by twice.
    #[must_use]
    pub fn filter<T: serde::de::DeserializeOwned>(mut self, column: Column<M, T>) -> Self {
        let name = column.name();
        assert!(
            self.filters.iter().all(|filter| filter.name != name),
            "Navis: the table of `{}` filters by `{name}` twice",
            M::META.name
        );
        self.filters.push(filter::FilterSpec::of::<T>(name, M::META.name));
        self
    }

    /// Where a click on a row leads, worked out from the row. Without it a row the user may
    /// change opens its form, as its edit button does.
    #[must_use]
    pub fn row_url(mut self, address: impl Fn(&M) -> String + Send + Sync + 'static) -> Self {
        self.row_url = Some(Arc::new(address));
        self
    }

    /// Lets users put the columns in their own order in the column manager.
    #[must_use]
    pub fn reorderable_columns(mut self) -> Self {
        self.reorderable = true;
        self
    }

    /// How many rows a page shows until the user picks another size: 10, 25, 50 or 100.
    ///
    /// # Panics
    ///
    /// When `rows` is not one of those sizes.
    #[must_use]
    pub fn per_page(mut self, rows: u64) -> Self {
        assert!(
            list::PAGE_SIZES.contains(&rows),
            "Navis: a page shows 10, 25, 50 or 100 rows, not {rows}"
        );
        self.per_page = rows;
        self
    }

    /// The order of the rows until the user sorts them. Newest first by default.
    #[must_use]
    pub fn default_sort<T>(mut self, column: Column<M, T>, direction: Direction) -> Self {
        self.default_sort = Some((column.name(), direction));
        self
    }

    /// How long typing in the search box pauses before it searches, for this table; the
    /// panel's [`debounce`](crate::Panel::debounce) otherwise. `Duration::ZERO` searches on
    /// every key.
    ///
    /// ```ignore
    /// table.search_debounce(Duration::from_millis(800))
    /// ```
    #[must_use]
    pub fn search_debounce(mut self, pause: Duration) -> Self {
        self.search_debounce = Some(pause);
        self
    }

    /// When the search box searches: as the user types (the default), only on Enter, or when
    /// the box loses the focus.
    ///
    /// ```ignore
    /// table.search_on(Trigger::Enter)
    /// ```
    #[must_use]
    pub fn search_on(mut self, on: Trigger) -> Self {
        self.search_on = on;
        self
    }

    /// How long typing in the boxes of the filter named last pauses before it applies; the
    /// panel's [`debounce`](crate::Panel::debounce) otherwise. Filters of values to tick apply
    /// at once, and a range when the user is done with both its ends (Enter, its Apply button,
    /// or leaving its form), so neither takes a pause.
    ///
    /// ```ignore
    /// table.filter(Product::name).debounce(Duration::from_millis(300))
    /// ```
    ///
    /// # Panics
    ///
    /// When the table names no filter before it.
    #[must_use]
    pub fn debounce(mut self, pause: Duration) -> Self {
        let model = M::META.name;
        let filter = self
            .filters
            .last_mut()
            .unwrap_or_else(|| panic!("Navis: the table of `{model}` sets a debounce before naming a filter"));
        filter.debounce = Some(pause);
        self
    }

    /// Doesn't count the rows: the table shows "previous" and "next" without page numbers or a
    /// total, which saves a query that is slow on very large tables.
    #[must_use]
    pub fn without_count(mut self) -> Self {
        self.counted = false;
        self
    }

    /// An "Export" button in the toolbar that downloads the table as it is shown, as CSV: its
    /// search, filters and sort, the columns the user shows in their order, every page. The
    /// file is written as it is sent, a few hundred rows at a time, so a large table never sits
    /// in memory. Headings are in the user's language, with a money column's currency
    /// (`Price (USD)`); values are raw, for a spreadsheet to compute with: numbers with a dot,
    /// money in whole units (`19.99`), dates and times ISO 8601, moments in UTC (`…Z`), yes or
    /// no as `true` and `false`, an enum's value as stored. RFC 4180: commas, quotes where
    /// needed, CRLF; UTF-8 with a byte order mark, which Excel needs to read anything but
    /// English, and other programs skip. A text that a spreadsheet would run as a formula
    /// (`=`, `+`, `-`, `@` first) starts with `'`. Whoever may see the table may export it.
    #[must_use]
    pub fn export_csv(mut self) -> Self {
        self.export = true;
        self
    }
}

/// A value given for a badge's colour or an icon, as the text its column's values are
/// compared by.
fn value_text(value: impl serde::Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(text)) => text,
        Ok(serde_json::Value::Number(number)) => number.to_string(),
        Ok(serde_json::Value::Bool(flag)) => flag.to_string(),
        other => panic!("Navis: a value of a column is given as a text or a number, not {other:?}"),
    }
}

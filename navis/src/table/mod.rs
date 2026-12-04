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
//!         .column(Product::price_cents).label("Price").money_minor("USD").sortable()
//!         .column(Product::status).badge().color("active", Color::Success)
//! }
//! ```

pub(crate) mod cell;
pub(crate) mod list;

use laravel::db::Value;
use laravel::model::{Column, Model};

/// A colour from the panel's palette.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
        currency: String,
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
    pub read: for<'a> fn(&'a M) -> Value<'a>,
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
}

impl<M> ColumnSpec<M> {
    fn new(name: &'static str, read: for<'a> fn(&'a M) -> Value<'a>) -> Self {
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
}

impl<M: Model> Table<M> {
    /// The table generated from the model.
    pub(crate) fn generated() -> Self {
        Self {
            generated: M::META
                .columns
                .iter()
                .map(|field| ColumnSpec::new(field.name, field.value))
                .collect(),
            named: Vec::new(),
            per_page: 25,
            default_sort: None,
            counted: true,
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
        self.named.push(ColumnSpec::new(field.name, field.value));
        self
    }

    /// The column being described: the last one named.
    fn last(&mut self) -> &mut ColumnSpec<M> {
        let model = M::META.name;
        self.named
            .last_mut()
            .unwrap_or_else(|| panic!("Navis: the table of `{model}` sets a column option before naming a column"))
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
    #[must_use]
    pub fn searchable(mut self) -> Self {
        self.last().searchable = Some(true);
        self
    }

    /// Lets the table be sorted by this column.
    #[must_use]
    pub fn sortable(mut self) -> Self {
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
    /// enum, `.color(Status::Active, Color::Success)`.
    ///
    /// # Panics
    ///
    /// When the value doesn't serialize to text or a number.
    #[must_use]
    pub fn color(mut self, value: impl serde::Serialize, color: Color) -> Self {
        let text = match serde_json::to_value(value) {
            Ok(serde_json::Value::String(text)) => text,
            Ok(serde_json::Value::Number(number)) => number.to_string(),
            Ok(serde_json::Value::Bool(flag)) => flag.to_string(),
            other => panic!("Navis: a badge's colour is given for a text or a number, not {other:?}"),
        };
        self.last().colors.push((text, color));
        self
    }

    /// Shows the value as money in `currency`, an ISO 4217 code such as `USD`.
    #[must_use]
    pub fn money(self, currency: impl Into<String>) -> Self {
        self.show(Show::Money {
            currency: currency.into(),
            minor: false,
        })
    }

    /// Money kept in the currency's smallest unit, such as cents: `1999` shows as `$19.99`.
    #[must_use]
    pub fn money_minor(self, currency: impl Into<String>) -> Self {
        self.show(Show::Money {
            currency: currency.into(),
            minor: true,
        })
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

    /// What an empty value shows as: text, or the id of a message in the application's
    /// translations. A dash by default.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self {
        self.last().placeholder = Some(text.into());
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

    /// Doesn't count the rows: the table shows "previous" and "next" without page numbers or a
    /// total, which saves a query that is slow on very large tables.
    #[must_use]
    pub fn without_count(mut self) -> Self {
        self.counted = false;
        self
    }
}

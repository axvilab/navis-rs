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
//!
//! A belongs-to the resource lists in `relations(..)` is a column too: it shows the related
//! record's title through the related resource, or the column [`Table::show`] names, linked to
//! that record:
//!
//! ```ignore
//! table.column(Order::customer).show(Customer::name).searchable().sortable()
//! ```
//!
//! A has-many or many-to-many relation shows the related records' titles, or a count or another
//! aggregate of them, of the records the user sees:
//!
//! ```ignore
//! table
//!     .column(Post::tags).at_most(2)
//!     .column(Customer::orders).count().sortable()
//!     .column(Customer::orders).sum(Order::total_cents).money_minor(Currency::USD)
//! ```

pub(crate) mod cell;
pub(crate) mod columns;
pub(crate) mod export;
pub(crate) mod filter;
pub(crate) mod list;

use std::any::{Any, TypeId};
use std::borrow::Cow;
use std::collections::HashMap;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use laravel::db::{Builder, Condition, Expr, IntoExpr, Value};
use laravel::model::{Column, Eager, JoinItem, ManyToMany, Model, Numeric, Ordered, Relation};

use crate::Currency;
use crate::form::ByColumn;
use crate::icon::Icon;
use crate::relation::{Related, RelationKind, RelationSpec};

/// A related record as a relation's column shows it: its title, the values of the columns
/// [`Table::show`] names, its key, which its page's address holds, and whether the user may
/// change it, so its cell leads to its form.
#[derive(Clone, Debug)]
pub(crate) struct Titled {
    pub title: String,
    pub key: String,
    pub values: HashMap<&'static str, Value<'static>>,
    pub edit: bool,
    /// The record has its own page the user may open.
    pub view: bool,
}

/// Reads the related records some relation's columns show for some rows, given the values the
/// rows hold, in one query; the records come back by those values, as text. It owns its query,
/// so a download asks it again for every chunk.
pub(crate) type TitleLookup = Arc<
    dyn Fn(Vec<Value<'static>>) -> Pin<Box<dyn Future<Output = laravel::Result<HashMap<String, Titled>>> + Send>>
        + Send
        + Sync,
>;

/// What a relation's column shows on one page.
pub(crate) enum ColumnTitles<'a> {
    /// The user doesn't see the related resource: every record is "Hidden".
    Hidden,
    /// The related records, shared by the page's columns of relations to the same resource; the
    /// related resource's address; and how the related resource shows the column `.show(..)`
    /// names, when it names one.
    Shown {
        records: Arc<HashMap<String, Titled>>,
        link: String,
        look: Option<Look<'a>>,
    },
}

/// How a column shows its values: what a relation's column showing a column of the related
/// model borrows from the related resource's own column, where it sets nothing itself.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Look<'a> {
    pub show: &'a Show,
    pub colors: &'a [(String, Color)],
    pub icons: &'a [(String, Icon)],
    pub icon: Option<Icon>,
    /// The column holds one of an enum's values, shown in words.
    pub choices: bool,
    /// A time shows its seconds.
    pub seconds: bool,
}

impl<'a> Look<'a> {
    /// This look, with what it leaves unset taken from `under`.
    pub(crate) fn over(self, under: Self) -> Self {
        Self {
            show: if *self.show == Show::Auto {
                under.show
            } else {
                self.show
            },
            colors: if self.colors.is_empty() {
                under.colors
            } else {
                self.colors
            },
            icons: if self.icons.is_empty() { under.icons } else { self.icons },
            icon: self.icon.or(under.icon),
            choices: self.choices || under.choices,
            seconds: self.seconds || under.seconds,
        }
    }
}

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

/// What a colour means, wherever the panel shows one: a badge, a button, an icon, a notice. The
/// theme decides which colour each is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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

/// A window width from which a column is shown, for
/// [`visible_from`](Table::visible_from).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Screen {
    /// 40rem (640 px) and wider: past a phone.
    Small,
    /// 48rem (768 px) and wider: a tablet held upright.
    Medium,
    /// 64rem (1024 px) and wider: a tablet on its side, a small laptop.
    Large,
    /// 80rem (1280 px) and wider.
    ExtraLarge,
    /// 96rem (1536 px) and wider.
    Wide,
}

impl Screen {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Small => "sm",
            Self::Medium => "md",
            Self::Large => "lg",
            Self::ExtraLarge => "xl",
            Self::Wide => "2xl",
        }
    }
}

/// How wide a column is: `.width(Width::Rem(12))`. Without one, a column of text shares the
/// room the table has to spare with the other text columns, and every other column keeps to
/// its values' width.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Width {
    /// As wide as its values, and a share of the room to spare, whatever it shows.
    Auto,
    /// A share of the room to spare among the columns that take one: `Fr(2)` takes twice what
    /// a column of text, or `Fr(1)`, does.
    Fr(u8),
    /// This many rem; a longer value ends in an ellipsis.
    Rem(u16),
    /// This share of the table's width.
    Percent(u8),
}

impl Width {
    /// The width in CSS, for a length.
    pub(crate) fn css(self) -> Option<String> {
        match self {
            Self::Rem(rem) => Some(format!("{rem}rem")),
            Self::Percent(percent) => Some(format!("{percent}%")),
            Self::Auto | Self::Fr(_) => None,
        }
    }
}

/// Where a row's actions show, besides edit, which is always a button: in the row's "⋯" menu,
/// as buttons beside edit, or the first few as buttons and the rest in the menu.
/// [`Table::row_actions`], [`Panel::row_actions`](crate::Panel::row_actions). Without one a
/// row shows a lone action with an icon as a button and more than one in the menu. Delete is
/// always the last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RowActions {
    Menu,
    Inline,
    /// This many as buttons, in the order the resource lists them, the rest in the menu.
    FirstInline(u8),
}

/// How a row's action buttons look: [`Table::row_action_look`],
/// [`Panel::row_action_look`](crate::Panel::row_action_look).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ActionLook {
    /// The icon alone, its label in a tooltip and for screen readers; the label for an action
    /// without an icon.
    #[default]
    Icon,
    IconAndLabel,
}

/// A size a user may pick for a table's pages: [`Table::page_sizes`],
/// [`Panel::page_sizes`](crate::Panel::page_sizes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PageSize {
    /// This many rows.
    Rows(u16),
    /// Every row, up to a thousand; past them the pages go on.
    All,
}

impl PageSize {
    /// The rows a page of this size holds.
    pub(crate) fn rows(self) -> u64 {
        match self {
            Self::Rows(rows) => u64::from(rows).clamp(1, list::ALL_ROWS),
            Self::All => list::ALL_ROWS,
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
    pub name: Cow<'static, str>,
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
    /// The narrowest window the column is shown in.
    pub visible_from: Option<Screen>,
    /// How wide the column is, and at least and at most.
    pub width: Option<Width>,
    pub min_width: Option<Width>,
    pub max_width: Option<Width>,
    /// A long value goes on over more lines instead of ending in an ellipsis.
    pub wrap: bool,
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
    /// A time or a moment shows its seconds.
    pub seconds: bool,
    /// The belongs-to the column shows, whose key `read` reads from the row.
    pub relation: Option<RelationColumn>,
    /// The to-many relation the column shows; `read` reads the row's key.
    pub many: Option<ManyColumn<M>>,
}

/// Adds what a to-many column shows to the query of a page of rows, given the condition that
/// keeps the related records the user sees.
pub(crate) type Load<M> = Arc<dyn Fn(Builder<M>, Condition) -> Builder<M> + Send + Sync>;

/// Adds a to-many column's titles to the query of a page of rows: at most this many related
/// records the condition keeps, all without, and how many there are.
pub(crate) type TitlesLoad<M> = Arc<dyn Fn(Builder<M>, Condition, Option<u64>) -> Builder<M> + Send + Sync>;

/// Reads an aggregate from a row as JSON: the framework writes it beside the row's columns.
pub(crate) type FromJson = Arc<dyn Fn(&serde_json::Value) -> Value<'static> + Send + Sync>;

/// A relation's query of `N` keeping the rows that meet a condition: the typed start of a
/// to-many column's sums, kept as `dyn Any` until [`Table::sum`] and its kin know `N`.
type EagerOf<M, N> = Arc<dyn Fn(Condition) -> Eager<M, N> + Send + Sync>;

/// A column that shows the records a to-many relation (has-many, many-to-many, through) leads
/// to: their titles, or a count or another aggregate of them. Every value is read for the whole
/// page with the page's query, and each counts only the related records the user sees.
pub(crate) struct ManyColumn<M> {
    /// The relation's name; the column is named by it and by what it shows: `orders_count`.
    pub relation: &'static str,
    pub related: TypeId,
    pub related_name: &'static str,
    /// The related records are the row's own (has-many), so a column of theirs points back.
    pub owned: bool,
    pub shows: Many,
    /// A click on "+3" shows every title in the cell, and another hides them again.
    pub expandable: bool,
    /// Loads at most `n` related records the condition keeps, and their count.
    pub titles: TitlesLoad<M>,
    pub count: Load<M>,
    pub exists: Load<M>,
    /// The aggregate of [`Many::Of`], once [`Table::sum`] or its kin typed it.
    pub of: Option<(Load<M>, FromJson)>,
    /// The number of related records the condition keeps, as a subquery to sort by.
    pub count_expr: Arc<dyn Fn(Condition) -> Expr + Send + Sync>,
    /// Whether a related record meets the condition, to search and sort by.
    pub exists_where: Arc<dyn Fn(Condition) -> Condition + Send + Sync>,
    eager: Arc<dyn Any + Send + Sync>,
}

/// A to-many column's value in one row.
#[derive(Clone, Debug)]
pub(crate) enum ManyCell {
    /// A count, a sum and the like.
    Value(Value<'static>),
    /// The keys of the related records loaded, as JSON, and how many the row has.
    Titles { keys: Vec<serde_json::Value>, total: u64 },
}

impl ManyCell {
    /// A related record's key as text, as the records read for a page are found by.
    pub(crate) fn plain(key: &serde_json::Value) -> String {
        match key {
            serde_json::Value::String(text) => text.clone(),
            other => other.to_string(),
        }
    }

    /// A related record's key as a value of a query.
    pub(crate) fn value(key: &serde_json::Value) -> Value<'static> {
        match key {
            serde_json::Value::Number(number) if let Some(whole) = number.as_i64() => Value::BigInteger(Some(whole)),
            other => Value::Text(Some(Self::plain(other).into())),
        }
    }
}

/// What a to-many column shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Many {
    /// The related records' titles, this many at most, then how many more: "Rust, Laravel +2".
    Titles(u8),
    Count,
    Exists,
    /// An aggregate of the related records' column.
    Of(Function, &'static str),
}

/// What an aggregate computes over a column of the related records.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Function {
    Sum,
    Max,
    Min,
    Avg,
}

impl Function {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Max => "max",
            Self::Min => "min",
            Self::Avg => "avg",
        }
    }
}

impl Many {
    /// The key the framework writes the value under in a row's JSON, for the relation `name`.
    pub(crate) fn key(self, name: &str) -> String {
        match self {
            Self::Titles(_) => name.to_owned(),
            Self::Count => format!("{name}_count"),
            Self::Exists => format!("{name}_exists"),
            Self::Of(function, column) => format!("{name}_{}_{column}", function.as_str()),
        }
    }
}

/// The titles a to-many column shows by default.
const TITLES: u8 = 3;

/// Makes the column of a to-many relation's titles: what a record's page shows a relation by
/// when the table has no column of it.
pub(crate) type ManyMaker<M> = Arc<dyn Fn() -> ManyColumn<M> + Send + Sync>;

impl<M: Model> ManyColumn<M> {
    /// What makes the column of the relation `F`'s titles, for a record's page.
    pub(crate) fn maker<N: Model, F: Relation<M, Related = N> + Copy + Send + Sync + 'static>(
        name: &'static str,
        relation: F,
        related_name: &'static str,
    ) -> ManyMaker<M> {
        Arc::new(move || Self::of(name, relation, related_name, false))
    }

    /// The column of the relation `F` to `N`.
    fn of<N: Model, F: Relation<M, Related = N>>(
        name: &'static str,
        relation: F,
        related_name: &'static str,
        owned: bool,
    ) -> Self {
        let eager: EagerOf<M, N> = Arc::new(move |condition| relation.query(move |query| query.filter(condition)));
        let titles = Arc::clone(&eager);
        let count = Arc::clone(&eager);
        let exists = Arc::clone(&eager);
        Self {
            relation: name,
            related: TypeId::of::<N>(),
            related_name,
            owned,
            shows: Many::Titles(TITLES),
            expandable: true,
            titles: Arc::new(move |query, condition, most| {
                let limited = relation.query({
                    let condition = condition.clone();
                    move |query| {
                        let query = query.filter(condition);
                        match most {
                            Some(most) => query.limit(most),
                            None => query,
                        }
                    }
                });
                query.with(limited).with_count(titles(condition))
            }),
            count: Arc::new(move |query, condition| query.with_count(count(condition))),
            exists: Arc::new(move |query, condition| query.with_exists(exists(condition))),
            of: None,
            count_expr: Arc::new(move |condition| relation.count_where(condition).into_expr()),
            exists_where: Arc::new(move |condition| relation.exists_where(condition)),
            eager: Arc::new(eager),
        }
    }

    /// What loads the column's values with the rows, given the condition on the related
    /// records. On a `page` a titles column loads the titles it shows and twenty more, which
    /// a click on "+3" shows (or the pointer, resting on it); a download loads them all.
    pub(crate) fn loader(&self, page: bool) -> Option<Load<M>> {
        match self.shows {
            Many::Titles(most) => {
                let titles = Arc::clone(&self.titles);
                let most = page.then_some(u64::from(most) + 20);
                Some(Arc::new(move |query, condition| titles(query, condition, most)))
            }
            Many::Count => Some(Arc::clone(&self.count)),
            Many::Exists => Some(Arc::clone(&self.exists)),
            Many::Of(..) => self.of.as_ref().map(|(load, _)| Arc::clone(load)),
        }
    }

    /// What reads the column's values from rows written as JSON.
    pub(crate) fn reader(&self) -> ManyReader {
        ManyReader {
            relation: self.relation,
            shows: self.shows,
            of: self.of.as_ref().map(|(_, read)| Arc::clone(read)),
        }
    }
}

/// Reads a to-many column's values from rows written as JSON.
#[derive(Clone)]
pub(crate) struct ManyReader {
    relation: &'static str,
    pub shows: Many,
    of: Option<FromJson>,
}

impl ManyReader {
    /// The column's value in a row written as JSON, `key` being the name of the related
    /// model's key in its JSON: the keys of the related records loaded and how many there are,
    /// for titles.
    pub(crate) fn read(&self, row: &serde_json::Value, key: &str) -> ManyCell {
        let name = self.relation;
        let found = row.get(self.shows.key(name)).unwrap_or(&serde_json::Value::Null);
        match self.shows {
            Many::Titles(_) => {
                // A relation of one record, such as a has-one-through, loads it alone or `null`.
                let one = std::slice::from_ref(found);
                let records = match found {
                    serde_json::Value::Array(records) => records.as_slice(),
                    serde_json::Value::Object(_) => one,
                    _ => &[],
                };
                let keys = records.iter().filter_map(|record| record.get(key)).cloned().collect();
                let total = row
                    .get(Many::Count.key(name))
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0);
                ManyCell::Titles { keys, total }
            }
            Many::Count => ManyCell::Value(Value::BigInteger(found.as_i64())),
            Many::Exists => ManyCell::Value(Value::Boolean(found.as_bool())),
            Many::Of(..) => match &self.of {
                Some(read) => ManyCell::Value(read(found)),
                None => ManyCell::Value(Value::Text(None)),
            },
        }
    }
}

/// A column that shows a belongs-to's record: the row holds its key, or the value of the
/// related column `owner`, in `foreign_key`; the related resource gives its title, or the
/// value of its column `show`.
#[derive(Clone, Debug)]
pub(crate) struct RelationColumn {
    pub foreign_key: &'static str,
    pub owner: Option<&'static str>,
    /// The related model, by type and by name.
    pub related: TypeId,
    pub related_name: &'static str,
    pub show: Option<&'static str>,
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

    /// How the column shows its values.
    pub(crate) fn look(&self) -> Look<'_> {
        Look {
            show: &self.show,
            colors: &self.colors,
            icons: &self.icons,
            icon: self.icon,
            choices: self.choices.is_some(),
            seconds: self.seconds,
        }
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
            name: Cow::Borrowed(name),
            label: None,
            read,
            show: Show::Auto,
            colors: Vec::new(),
            searchable: None,
            sortable: None,
            copyable: false,
            align: None,
            visible_from: None,
            width: None,
            min_width: None,
            max_width: None,
            wrap: false,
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
            seconds: false,
            relation: None,
            many: None,
        }
    }

    /// Whether the column shows `name` on a record's page: the model's column of that name, a
    /// belongs-to by its key or its name, or a to-many relation's titles.
    pub(crate) fn shows(&self, name: &str) -> bool {
        match (&self.relation, &self.many) {
            (Some(relation), _) => relation.foreign_key == name || self.name == name,
            (None, Some(many)) => many.relation == name && matches!(many.shows, Many::Titles(_)),
            (None, None) => self.name == name,
        }
    }

    /// The column of the model the cells read: the belongs-to's key for a relation's column.
    pub(crate) fn field(&self) -> &str {
        self.relation
            .as_ref()
            .map_or(&self.name, |relation| relation.foreign_key)
    }

    /// The column showing the belongs-to `relation`, whose key the model reads with `read`.
    fn of_relation(relation: &RelationSpec, read: Read<M>) -> Option<Self> {
        let (RelationKind::BelongsTo { foreign_key, owner }, Related::Model { model, name }) =
            (&relation.kind, relation.related)
        else {
            return None;
        };
        let mut column = Self::new(relation.name, read);
        column.relation = Some(RelationColumn {
            foreign_key,
            owner: owner.map(|owner| owner.name),
            related: model,
            related_name: name,
            show: None,
        });
        Some(column)
    }
}

/// What [`Table::column`] takes: a column of the model, or a relation the resource lists in
/// `relations(..)`: a belongs-to shows the related record, a to-many relation the related
/// records' titles or an aggregate of them.
pub trait ColumnOf<M: Model, K> {
    /// The column of the table it names: the model's column `name`, or the relation `name`.
    #[doc(hidden)]
    fn named(self, relations: &[RelationSpec]) -> Result<Named<M>, String>;
}

/// A column [`ColumnOf`] names.
#[doc(hidden)]
pub struct Named<M>(NamedKind<M>);

enum NamedKind<M> {
    /// A column of the model, or a belongs-to.
    Plain(&'static str),
    /// A to-many relation.
    Many(&'static str, Box<ManyColumn<M>>),
}

/// Tells [`ColumnOf`] a relation whose method returns a query of `N`: a belongs-to, a has-one,
/// a has-many or a relation through others.
pub struct ByQuery<N>(PhantomData<fn() -> N>);

/// Tells [`ColumnOf`] a many-to-many relation to `N` through `J`.
pub struct ByJoin<N, J>(PhantomData<fn() -> (N, J)>);

impl<M: Model, T> ColumnOf<M, ByColumn<T>> for Column<M, T> {
    fn named(self, _relations: &[RelationSpec]) -> Result<Named<M>, String> {
        Ok(Named(NamedKind::Plain(self.name())))
    }
}

/// The relation `F` of `relations`, or why a column can't name it.
fn listed(relations: &[RelationSpec], method: TypeId) -> Result<&RelationSpec, String> {
    RelationSpec::find(relations, method)
        .ok_or_else(|| "names a relation its resource doesn't list; name it in the attribute: `relations(..)`".into())
}

impl<M: Model, N: Model, F: Fn(&M) -> Builder<N> + Copy + Send + Sync + 'static> ColumnOf<M, ByQuery<N>> for F {
    fn named(self, relations: &[RelationSpec]) -> Result<Named<M>, String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        match relation.kind {
            RelationKind::BelongsTo { .. } => Ok(Named(NamedKind::Plain(relation.name))),
            RelationKind::Owned { .. } => Ok(Named(NamedKind::Many(
                relation.name,
                Box::new(ManyColumn::of(relation.name, self, N::META.name, true)),
            ))),
            _ => Err(format!("names `{}`, which a column can't show yet", relation.name)),
        }
    }
}

impl<M, N, J, F> ColumnOf<M, ByJoin<N, J>> for F
where
    M: Model,
    N: Model,
    J: JoinItem<N>,
    F: Fn(&M) -> ManyToMany<M, N, J> + Copy + Send + Sync + 'static,
{
    fn named(self, relations: &[RelationSpec]) -> Result<Named<M>, String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        Ok(Named(NamedKind::Many(
            relation.name,
            Box::new(ManyColumn::of(relation.name, self, N::META.name, false)),
        )))
    }
}

/// What [`Table::filter`] takes: a column of the model, or a relation the resource lists in
/// `relations(..)`: a belongs-to or many-to-many filters by the related records picked, a
/// has-many by whether there are any.
pub trait FilterOf<M: Model, K> {
    /// The filter it names, or why it can't be one.
    #[doc(hidden)]
    fn filter(self, relations: &[RelationSpec]) -> Result<Filtered, String>;
}

/// A filter [`FilterOf`] names.
#[doc(hidden)]
pub struct Filtered(filter::FilterSpec);

impl<M: Model, T: serde::de::DeserializeOwned> FilterOf<M, ByColumn<T>> for Column<M, T> {
    fn filter(self, _relations: &[RelationSpec]) -> Result<Filtered, String> {
        Ok(Filtered(filter::FilterSpec::of::<T>(self.name(), M::META.name)))
    }
}

impl<M: Model, N: Model, F: Fn(&M) -> Builder<N> + Copy + Send + Sync + 'static> FilterOf<M, ByQuery<N>> for F {
    fn filter(self, relations: &[RelationSpec]) -> Result<Filtered, String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        let (by, kind) = match relation.kind {
            RelationKind::BelongsTo { foreign_key, owner } => (
                filter::FilterRelation::BelongsTo {
                    related: TypeId::of::<N>(),
                    foreign_key,
                    owner,
                },
                filter::FilterKind::Records,
            ),
            RelationKind::Owned { .. } => (
                filter::FilterRelation::Many {
                    related: TypeId::of::<N>(),
                    exists_where: Arc::new(move |condition| self.exists_where(condition)),
                    count_where: Arc::new(move |condition| self.count_where(condition)),
                },
                filter::FilterKind::Has,
            ),
            _ => {
                return Err(format!(
                    "filters by `{}`, which a filter can't go through yet",
                    relation.name
                ));
            }
        };
        Ok(Filtered(filter::FilterSpec::of_relation(
            relation.name,
            by,
            kind,
            M::META.name,
        )))
    }
}

impl<M, N, J, F> FilterOf<M, ByJoin<N, J>> for F
where
    M: Model,
    N: Model,
    J: JoinItem<N>,
    F: Fn(&M) -> ManyToMany<M, N, J> + Copy + Send + Sync + 'static,
{
    fn filter(self, relations: &[RelationSpec]) -> Result<Filtered, String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        let by = filter::FilterRelation::Many {
            related: TypeId::of::<N>(),
            exists_where: Arc::new(move |condition| self.exists_where(condition)),
            count_where: Arc::new(move |condition| self.count_where(condition)),
        };
        Ok(Filtered(filter::FilterSpec::of_relation(
            relation.name,
            by,
            filter::FilterKind::Records,
            M::META.name,
        )))
    }
}

/// Reads a value of type `T` the framework wrote into a row's JSON; empty when it is `null` or
/// can't be read.
fn from_json<T: serde::de::DeserializeOwned + Into<Value<'static>>>() -> FromJson {
    Arc::new(|json| match serde_json::from_value::<Option<T>>(json.clone()) {
        Ok(Some(value)) => value.into(),
        _ => Value::Text(None),
    })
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
    /// How many rows a page shows to begin with, and which sizes the user may pick; the
    /// panel's when not set.
    pub(crate) per_page: Option<u64>,
    pub(crate) page_sizes: Option<Vec<PageSize>>,
    /// Pages at all: without them the table shows every row, up to a thousand.
    pub(crate) paginated: bool,
    /// Links to the first and the last page; the panel's choice when not set.
    pub(crate) extreme_links: Option<bool>,
    pub(crate) default_sort: Option<(&'static str, Direction)>,
    /// Whether the table counts its rows to show page numbers and a total.
    pub(crate) counted: bool,
    /// The headings over groups of columns, as given.
    pub(crate) groups: Vec<String>,
    /// Whether users may put the columns in their own order.
    pub(crate) reorderable: bool,
    /// How many columns the column manager's list takes.
    pub(crate) manager_columns: crate::form::Columns,
    /// Where a click on a row leads, instead of the row's form.
    pub(crate) row_url: Option<RowText<M>>,
    pub(crate) filters: Vec<filter::FilterSpec>,
    /// How long typing pauses before a search; the panel's when not set.
    pub(crate) search_debounce: Option<Duration>,
    /// How many of a filter's values its chip names; the panel's when not set.
    pub(crate) chip_values: Option<usize>,
    pub(crate) search_on: Trigger,
    /// Whether users may download the table as CSV.
    pub(crate) export: bool,
    /// Where the rows' actions show and how they look; the panel's when not set.
    pub(crate) row_actions: Option<RowActions>,
    pub(crate) action_look: Option<ActionLook>,
    /// The relations the resource lists, which [`column`](Self::column) may name.
    relations: Vec<RelationSpec>,
}

impl<M: Model> Table<M> {
    /// The table generated from the model: a column for each of its columns, the key of a
    /// listed belongs-to showing the related record instead.
    pub(crate) fn generated(relations: Vec<RelationSpec>) -> Self {
        Self {
            generated: M::META
                .columns
                .iter()
                .map(|field| {
                    relations
                        .iter()
                        .find_map(|relation| match relation.kind {
                            RelationKind::BelongsTo { foreign_key, .. } if foreign_key == field.name => {
                                ColumnSpec::of_relation(relation, Read::Field(field.value))
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| ColumnSpec::new(field.name, Read::Field(field.value)))
                })
                .collect(),
            named: Vec::new(),
            per_page: None,
            page_sizes: None,
            paginated: true,
            extreme_links: None,
            default_sort: None,
            counted: true,
            groups: Vec::new(),
            reorderable: false,
            manager_columns: crate::form::Columns::One,
            row_url: None,
            filters: Vec::new(),
            search_debounce: None,
            chip_values: None,
            search_on: Trigger::Typing,
            export: false,
            row_actions: None,
            action_look: None,
            relations,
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

    /// The column `name` of the model as the table shows it: named, else generated.
    pub(crate) fn spec(&self, name: &str) -> Option<&ColumnSpec<M>> {
        self.named
            .iter()
            .chain(&self.generated)
            .find(|column| column.name == name && column.relation.is_none())
    }

    /// The table a record's page reads its values with: a column for each of `names` (a
    /// column of the model, the key of a belongs-to, a many-to-many's name), the resource's own
    /// where it has one, else as the generated table has it, else a many-to-many's titles. A
    /// name no column can show is left out. A column's line under its value stays in the
    /// table: on the page every value is an entry of its own.
    pub(crate) fn for_record(mut self, names: &[&'static str]) -> Self {
        let mut taken = Vec::new();
        for name in names {
            let found = match self.named.iter().position(|column| column.shows(name)) {
                Some(at) => Some(self.named.remove(at)),
                None => self
                    .generated
                    .iter()
                    .position(|column| column.shows(name))
                    .map(|at| self.generated.remove(at)),
            };
            if let Some(mut column) = found.or_else(|| self.titles_of(name)) {
                column.description = None;
                taken.push(column);
            }
        }
        self.named = taken;
        self
    }

    /// The column of a record's page that shows `name`.
    pub(crate) fn record_column_mut(&mut self, name: &str) -> Option<&mut ColumnSpec<M>> {
        self.named.iter_mut().find(|column| column.shows(name))
    }

    /// Money as the form shows it, for the columns that set no look of their own.
    pub(crate) fn money_as(mut self, money: &[crate::form::Money]) -> Self {
        for column in &mut self.named {
            if column.show != Show::Auto || column.relation.is_some() || column.many.is_some() {
                continue;
            }
            if let Some(money) = money.iter().find(|money| money.field == column.name) {
                column.show = Show::Money {
                    currency: money.currency,
                    minor: money.minor,
                };
            }
        }
        self
    }

    /// The column of the titles of the many-to-many `name`, when it is one.
    fn titles_of(&self, name: &'static str) -> Option<ColumnSpec<M>> {
        let relation = self.relations.iter().find(|relation| relation.name == name)?;
        let make = relation.titles.as_ref()?.downcast_ref::<ManyMaker<M>>()?;
        let key = M::META.key.name();
        let field = M::META.columns.iter().find(|field| field.name == key)?;
        let mut column = ColumnSpec::new(name, Read::Field(field.value));
        column.many = Some(make());
        Some(column)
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
            if column.is_computed() || column.relation.is_some() {
                continue;
            }
            column.choices = enums
                .iter()
                .find(|(name, _)| *name == column.name)
                .map(|(_, values)| values.clone());
        }
        self
    }

    /// Shows a column of the model, or the record a belongs-to leads to: its title, as its
    /// resource gives it, or the column [`show`](Self::show) names, linked to the record; or the
    /// records a has-many or many-to-many relation leads to: their titles, or
    /// [`count`](Self::count), [`sum`](Self::sum) and their kin. The methods that follow change
    /// this column.
    ///
    /// ```ignore
    /// table.column(Order::number).column(Order::customer)
    /// ```
    ///
    /// # Panics
    ///
    /// When the relation isn't one the resource lists, or isn't one a column shows. A column
    /// named twice stops the application at start.
    #[must_use]
    #[track_caller]
    pub fn column<C: ColumnOf<M, K>, K>(mut self, column: C) -> Self {
        let named = match column.named(&self.relations) {
            Ok(Named(named)) => named,
            Err(problem) => panic!("Navis: the table of `{}` {problem}", M::META.name),
        };
        let name = match named {
            NamedKind::Plain(name) => name,
            NamedKind::Many(name, many) => {
                // `.count()` and its kin rename the column after this, so a name used twice is
                // found once the table is built: `checked`.
                let key = M::META.key.name();
                let Some(field) = M::META.columns.iter().find(|field| field.name == key) else {
                    panic!("Navis: `{}` has no column `{key}`", M::META.name);
                };
                let mut column = ColumnSpec::new(name, Read::Field(field.value));
                column.many = Some(*many);
                self.named.push(column);
                return self;
            }
        };
        assert!(
            self.named.iter().all(|named| named.name != name),
            "Navis: the table of `{}` names the column `{name}` twice",
            M::META.name
        );
        if let Some(relation) = self.relations.iter().find(|relation| relation.name == name) {
            let RelationKind::BelongsTo { foreign_key, .. } = relation.kind else {
                unreachable!("`named` takes only a belongs-to");
            };
            let field = M::META.columns.iter().find(|field| field.name == foreign_key);
            let Some(column) = field.and_then(|field| ColumnSpec::of_relation(relation, Read::Field(field.value)))
            else {
                panic!("Navis: `{}` has no column `{foreign_key}`", M::META.name);
            };
            self.named.push(column);
            return self;
        }
        let at = self.generated.iter().position(|generated| generated.name == name);
        let Some(at) = at else {
            panic!("Navis: `{}` has no column `{name}`", M::META.name);
        };
        let field = &M::META.columns[at];
        self.named.push(ColumnSpec::new(field.name, Read::Field(field.value)));
        self
    }

    /// What a belongs-to's column shows of the related record: the related model's `column`
    /// instead of its title. Searching and sorting the column look at it. Its value shows as the
    /// options that follow say (money, a date, a badge), and else as the related resource's
    /// table shows that column: an enum in words with its icons and colours, a moment on the
    /// panel's clock.
    ///
    /// ```ignore
    /// table.column(Order::customer).show(Customer::email).searchable().sortable()
    /// table.column(Order::customer).show(Customer::balance_cents).money_minor(Currency::USD)
    /// ```
    ///
    /// # Panics
    ///
    /// When the column being described doesn't show a belongs-to of `N`.
    #[must_use]
    #[track_caller]
    pub fn show<N: Model, T>(mut self, column: Column<N, T>) -> Self {
        let model = M::META.name;
        let last = self.last();
        let Some(relation) = last.relation.as_mut() else {
            panic!(
                "Navis: the table of `{model}` shows a column of `{}` in `{}`, which isn't a relation",
                N::META.name,
                last.name
            );
        };
        assert!(
            relation.related == TypeId::of::<N>(),
            "Navis: the table of `{model}` shows a column of `{}` in `{}`, which leads to `{}`",
            N::META.name,
            last.name,
            relation.related_name
        );
        relation.show = Some(column.name());
        self
    }

    /// The to-many column being described, for the option `what`.
    #[track_caller]
    fn many(&mut self, what: &str) -> &mut ManyColumn<M> {
        let model = M::META.name;
        let last = self.last();
        let name = last.name.clone();
        match last.many.as_mut() {
            Some(many) => many,
            None => panic!(
                "Navis: the table of `{model}` {what} in `{name}`, which isn't a has-many or many-to-many relation"
            ),
        }
    }

    /// The typed start of the to-many column being described, whose related model must be `N`.
    #[track_caller]
    fn eager_of<N: Model>(&mut self, what: &str) -> EagerOf<M, N> {
        let model = M::META.name;
        let name = self.last().name.clone();
        let many = self.many(what);
        match many.eager.downcast_ref::<EagerOf<M, N>>() {
            Some(eager) => Arc::clone(eager),
            None => panic!(
                "Navis: the table of `{model}` {what} of `{}` in `{name}`, which leads to `{}`",
                N::META.name,
                many.related_name
            ),
        }
    }

    /// How many related records a to-many column's row has, of those the user sees.
    ///
    /// ```ignore
    /// table.column(Customer::orders).count().sortable()
    /// ```
    ///
    /// # Panics
    ///
    /// When the column being described isn't a has-many or many-to-many relation.
    #[must_use]
    #[track_caller]
    pub fn count(mut self) -> Self {
        self.many("counts").shows = Many::Count;
        self.renamed()
    }

    /// Whether a to-many column's row has any related record the user sees, as a boolean.
    ///
    /// # Panics
    ///
    /// When the column being described isn't a has-many or many-to-many relation.
    #[must_use]
    #[track_caller]
    pub fn exists(mut self) -> Self {
        self.many("asks whether records exist").shows = Many::Exists;
        self.renamed()
    }

    /// The total of the related records' `column` that the user sees: 0 without any.
    ///
    /// ```ignore
    /// table.column(Customer::orders).sum(Order::total_cents).money_minor(Currency::USD)
    /// ```
    ///
    /// # Panics
    ///
    /// When the column being described isn't a to-many relation to `N`.
    #[must_use]
    #[track_caller]
    pub fn sum<N: Model, T: Numeric + 'static>(mut self, column: Column<N, T>) -> Self
    where
        T::Sum: Into<Value<'static>>,
    {
        let eager = self.eager_of::<N>("adds up a column");
        let load: Load<M> = Arc::new(move |query, condition| query.with_sum(eager(condition), column));
        self.aggregate(Function::Sum, column.name(), load, from_json::<T::Sum>())
    }

    /// The largest of the related records' `column` that the user sees: a number, text, a date
    /// or a moment; empty without any.
    ///
    /// # Panics
    ///
    /// When the column being described isn't a to-many relation to `N`.
    #[must_use]
    #[track_caller]
    pub fn max<N: Model, T: Ordered + 'static>(mut self, column: Column<N, T>) -> Self
    where
        T::Value: Into<Value<'static>>,
    {
        let eager = self.eager_of::<N>("picks the largest value of a column");
        let load: Load<M> = Arc::new(move |query, condition| query.with_max(eager(condition), column));
        self.aggregate(Function::Max, column.name(), load, from_json::<T::Value>())
    }

    /// The smallest of the related records' `column` that the user sees, as [`max`](Self::max)
    /// picks the largest.
    ///
    /// # Panics
    ///
    /// When the column being described isn't a to-many relation to `N`.
    #[must_use]
    #[track_caller]
    pub fn min<N: Model, T: Ordered + 'static>(mut self, column: Column<N, T>) -> Self
    where
        T::Value: Into<Value<'static>>,
    {
        let eager = self.eager_of::<N>("picks the smallest value of a column");
        let load: Load<M> = Arc::new(move |query, condition| query.with_min(eager(condition), column));
        self.aggregate(Function::Min, column.name(), load, from_json::<T::Value>())
    }

    /// The average of the related records' `column` that the user sees; empty without any.
    ///
    /// # Panics
    ///
    /// When the column being described isn't a to-many relation to `N`.
    #[must_use]
    #[track_caller]
    pub fn avg<N: Model, T: Numeric + 'static>(mut self, column: Column<N, T>) -> Self {
        let eager = self.eager_of::<N>("averages a column");
        let load: Load<M> = Arc::new(move |query, condition| query.with_avg(eager(condition), column));
        self.aggregate(Function::Avg, column.name(), load, from_json::<f64>())
    }

    #[track_caller]
    fn aggregate(mut self, function: Function, column: &'static str, load: Load<M>, read: FromJson) -> Self {
        let many = self.many("computes over a column");
        many.shows = Many::Of(function, column);
        many.of = Some((load, read));
        self.renamed()
    }

    /// Names the to-many column being described by its relation and what it shows, as the
    /// framework names the value: `orders_count`, `orders_sum_total_cents`.
    #[track_caller]
    fn renamed(mut self) -> Self {
        let column = self.last();
        let Some(many) = &column.many else {
            return self;
        };
        column.name = Cow::Owned(many.shows.key(many.relation));
        self
    }

    /// How many of the related records' titles a to-many column shows before "+2": three by
    /// default. A click on "+2" shows the rest (see [`expandable`](Self::expandable)).
    ///
    /// ```ignore
    /// table.column(Post::tags).at_most(2)
    /// ```
    ///
    /// # Panics
    ///
    /// When `titles` is 0, or the column being described isn't a to-many column showing titles.
    #[must_use]
    #[track_caller]
    pub fn at_most(mut self, titles: u8) -> Self {
        let model = M::META.name;
        let many = self.many("shows at most some titles");
        assert!(
            matches!(many.shows, Many::Titles(_)) && titles > 0,
            "Navis: the table of `{model}` shows at most {titles} titles where it shows no titles or none"
        );
        many.shows = Many::Titles(titles);
        self
    }

    /// Whether a click on "+2" after a to-many column's titles shows all of them in the cell,
    /// and "Show less" hides them again: on by default. Off, the rest are named where the
    /// pointer rests.
    ///
    /// ```ignore
    /// table.column(Post::tags).expandable(false)
    /// ```
    ///
    /// # Panics
    ///
    /// When the column being described isn't a to-many column.
    #[must_use]
    #[track_caller]
    pub fn expandable(mut self, expandable: bool) -> Self {
        self.many("expands its titles").expandable = expandable;
        self
    }

    /// Stops at start when a relation's column is sorted by without a column of the related
    /// model to sort by.
    pub(crate) fn checked(self) -> Self {
        if let Some(sizes) = &self.page_sizes {
            pages_checked(M::META.name, "table", sizes, self.per_page);
        }
        for (at, column) in self.named.iter().enumerate() {
            assert!(
                self.named[..at].iter().all(|named| named.name != column.name),
                "Navis: the table of `{}` names the column `{}` twice",
                M::META.name,
                column.name
            );
            if let Some(relation) = &column.relation {
                assert!(
                    column.sortable != Some(true) || relation.show.is_some(),
                    "Navis: the table of `{}` sorts by `{}`, which shows a title; name the column of `{}` to sort by: `.show(..)`",
                    M::META.name,
                    column.name,
                    relation.related_name
                );
            }
            if let Some(many) = &column.many
                && column.sortable == Some(true)
            {
                let problem = match many.shows {
                    Many::Titles(_) => Some("which shows titles; sort by how many there are: `.count()`"),
                    Many::Of(..) if !many.owned => {
                        Some("a sum or another value of a many-to-many relation; sort it by `.count()`")
                    }
                    _ => None,
                };
                if let Some(problem) = problem {
                    panic!(
                        "Navis: the table of `{}` sorts by `{}`, {problem}",
                        M::META.name,
                        column.name
                    );
                }
            }
        }
        self
    }

    /// The to-many columns sorted by an aggregate of a column of the related records, which
    /// needs the related records' key column pointing back: the relations' names.
    pub(crate) fn sorted_aggregates(&self) -> Vec<&'static str> {
        self.named
            .iter()
            .filter(|column| column.sortable == Some(true))
            .filter_map(|column| column.many.as_ref())
            .filter(|many| matches!(many.shows, Many::Of(..)))
            .map(|many| many.relation)
            .collect()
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

    fn shown_as(mut self, show: Show) -> Self {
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
        self.shown_as(Show::Badge)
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
        self.shown_as(Show::Money { currency, minor: false })
    }

    /// Money kept in the currency's smallest unit, such as cents: `1999` shows as `$19.99`.
    #[must_use]
    pub fn money_minor(self, currency: Currency) -> Self {
        self.shown_as(Show::Money { currency, minor: true })
    }

    /// Shows a number with thousands separators and `decimals` digits after the decimal point.
    #[must_use]
    pub fn numeric(self, decimals: u8) -> Self {
        self.shown_as(Show::Number { decimals })
    }

    /// Shows only the date of a date or a moment.
    #[must_use]
    pub fn date(self) -> Self {
        self.shown_as(Show::Date)
    }

    /// Shows the date and the time.
    #[must_use]
    pub fn date_time(self) -> Self {
        self.shown_as(Show::DateTime)
    }

    /// Shows only the time of day.
    #[must_use]
    pub fn time(self) -> Self {
        self.shown_as(Show::Time)
    }

    /// Shows a time, or a date and time, to the second; to the minute by default.
    #[must_use]
    pub fn with_seconds(mut self) -> Self {
        self.last().seconds = true;
        self
    }

    /// Shows how long ago the moment was: "3 hours ago".
    #[must_use]
    pub fn since(self) -> Self {
        self.shown_as(Show::Since)
    }

    /// Where the text sits in the cell.
    #[must_use]
    pub fn align(mut self, align: Align) -> Self {
        self.last().align = Some(align);
        self
    }

    /// Shows the column only in a window at least as wide as `screen`, leaving room for the
    /// others on a narrower one: `.visible_from(Screen::Large)`.
    #[must_use]
    pub fn visible_from(mut self, screen: Screen) -> Self {
        self.last().visible_from = Some(screen);
        self
    }

    /// How wide the column is: `.width(Width::Rem(12))`, `.width(Width::Fr(2))`. Without it a
    /// column of text shares the room to spare and the others keep to their values' width.
    ///
    /// # Panics
    ///
    /// At start, for `Width::Fr(0)`, `Width::Rem(0)` or a share outside 1 to 100 percent.
    #[must_use]
    #[track_caller]
    pub fn width(mut self, width: Width) -> Self {
        let model = M::META.name;
        let column = self.last();
        assert!(
            !matches!(width, Width::Fr(0) | Width::Rem(0) | Width::Percent(0))
                && !matches!(width, Width::Percent(101..)),
            "Navis: the table of `{model}` gives `{}` the width {width:?}; use a share of 1 or more, at least 1 rem, or 1 to 100 percent",
            column.name
        );
        column.width = Some(width);
        self
    }

    /// The narrowest the column gets, in rem: `.min_width(Width::Rem(8))`.
    ///
    /// # Panics
    ///
    /// At start, for anything but `Width::Rem(..)`.
    #[must_use]
    #[track_caller]
    pub fn min_width(mut self, width: Width) -> Self {
        let model = M::META.name;
        let column = self.last();
        assert!(
            matches!(width, Width::Rem(1..)),
            "Navis: the table of `{model}` gives `{}` the least width {width:?}; name it in rem: `Width::Rem(8)`",
            column.name
        );
        column.min_width = Some(width);
        self
    }

    /// The widest the column gets, in rem: a longer value ends in an ellipsis, its whole text
    /// where the pointer rests. `.max_width(Width::Rem(20))`.
    ///
    /// # Panics
    ///
    /// At start, for anything but `Width::Rem(..)`.
    #[must_use]
    #[track_caller]
    pub fn max_width(mut self, width: Width) -> Self {
        let model = M::META.name;
        let column = self.last();
        assert!(
            matches!(width, Width::Rem(1..)),
            "Navis: the table of `{model}` gives `{}` the most width {width:?}; name it in rem: `Width::Rem(20)`",
            column.name
        );
        column.max_width = Some(width);
        self
    }

    /// Whether a long value goes on over more lines rather than ending in an ellipsis; off by
    /// default.
    #[must_use]
    pub fn wrap(mut self, wrap: bool) -> Self {
        self.last().wrap = wrap;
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
    /// A relation the resource lists filters through the related resource, among the records
    /// the user sees there: a belongs-to by the records picked (`?customer=3,7`), a
    /// many-to-many by the records picked, keeping the rows linked to any of them
    /// (`?tags=1,4`), and a has-many or a relation through others by whether a row has any
    /// (`?orders=yes`). [`presence`](Self::presence) asks a many-to-many whether there are any
    /// too, [`records`](Self::records) has the others pick records, and
    /// [`at_least`](Self::at_least) asks any of them for a fewest number. Users who don't see the
    /// related resource don't get the filter.
    ///
    /// ```ignore
    /// table.filter(Product::status).filter(Product::released_on).filter(Product::price_cents)
    /// table.filter(Order::customer)
    /// table.filter(Post::tags)
    /// table.filter(Customer::orders)
    /// ```
    ///
    /// # Panics
    ///
    /// When the column holds a kind of value no filter is made for, such as a list, the
    /// relation isn't one the resource lists, or the name is filtered by twice.
    #[must_use]
    #[track_caller]
    pub fn filter<C: FilterOf<M, K>, K>(mut self, column: C) -> Self {
        let spec = match column.filter(&self.relations) {
            Ok(Filtered(spec)) => spec,
            Err(problem) => panic!("Navis: the table of `{}` {problem}", M::META.name),
        };
        let name = spec.name;
        assert!(
            self.filters.iter().all(|filter| filter.name != name),
            "Navis: the table of `{}` filters by `{name}` twice",
            M::META.name
        );
        self.filters.push(spec);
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

    /// Lays the column manager's list out in more than one column, for a table with many
    /// columns: `.column_manager_columns(Columns::Two)`. One column, in the table's order, by
    /// default; a long list scrolls inside the menu.
    #[must_use]
    pub fn column_manager_columns(mut self, columns: crate::form::Columns) -> Self {
        self.manager_columns = columns;
        self
    }

    /// How many rows a page shows until the user picks another size; the panel's
    /// [`per_page`](crate::Panel::per_page), 25, by default. It is one of the
    /// [`page_sizes`](Self::page_sizes).
    #[must_use]
    pub fn per_page(mut self, rows: u64) -> Self {
        self.per_page = Some(rows);
        self
    }

    /// The page sizes the user may pick: `.page_sizes([PageSize::Rows(20), PageSize::Rows(50),
    /// PageSize::All])`. The panel's [`page_sizes`](crate::Panel::page_sizes), 10, 25, 50 and
    /// 100, by default.
    #[must_use]
    pub fn page_sizes(mut self, sizes: impl IntoIterator<Item = PageSize>) -> Self {
        self.page_sizes = Some(sizes.into_iter().collect());
        self
    }

    /// Whether the table shows its rows a page at a time: on by default. Off, it shows every
    /// row, up to a thousand, with no page size to pick: for a table that stays small.
    #[must_use]
    pub fn paginated(mut self, paginated: bool) -> Self {
        self.paginated = paginated;
        self
    }

    /// Whether the pages have links to the first and the last page beside previous and next;
    /// the panel's [`extreme_page_links`](crate::Panel::extreme_page_links), off, by default.
    #[must_use]
    pub fn extreme_page_links(mut self, shown: bool) -> Self {
        self.extreme_links = Some(shown);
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

    /// Where the rows' actions show besides edit: `RowActions::Menu`, `RowActions::Inline` or
    /// `RowActions::FirstInline(2)`. An action's own [`shown`](crate::Action::shown) wins; the
    /// panel's [`row_actions`](crate::Panel::row_actions) otherwise.
    #[must_use]
    pub const fn row_actions(mut self, placement: RowActions) -> Self {
        self.row_actions = Some(placement);
        self
    }

    /// How the rows' action buttons look: the icon alone (by default) or with its label.
    #[must_use]
    pub const fn row_action_look(mut self, look: ActionLook) -> Self {
        self.action_look = Some(look);
        self
    }

    /// How many of the values a filter is set to its chip names before it counts the rest;
    /// the panel's [`chip_values`](crate::Panel::chip_values) otherwise, two by default.
    #[must_use]
    pub fn chip_values(mut self, count: usize) -> Self {
        self.chip_values = Some(count.max(1));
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

    /// Makes the filter just named of a many-to-many ask whether a row has any related record
    /// the user sees, or none (`?tags=yes`, `?tags=no`), in place of picking the records. A
    /// has-many's filter asks this already.
    ///
    /// ```ignore
    /// table.filter(Post::tags).presence()
    /// ```
    ///
    /// # Panics
    ///
    /// When the filter just named isn't one of a has-many or many-to-many.
    #[must_use]
    #[track_caller]
    pub fn presence(mut self) -> Self {
        self.last_to_many_filter("asks whether there are any").kind = filter::FilterKind::Has;
        self
    }

    /// Makes the filter just named of a has-many or a relation through others keep the rows
    /// with any of the related records picked (`?lines=4,9`), among those the user sees, in
    /// place of asking whether there are any. A many-to-many's filter picks records already.
    ///
    /// ```ignore
    /// table.filter(Customer::lines).records()
    /// ```
    ///
    /// # Panics
    ///
    /// When the filter just named isn't one of a has-many or many-to-many.
    #[must_use]
    #[track_caller]
    pub fn records(mut self) -> Self {
        self.last_to_many_filter("picks records").kind = filter::FilterKind::Records;
        self
    }

    /// Makes the filter just named of a has-many or many-to-many keep the rows with at least
    /// the number of related records the user types, of those the user sees
    /// (`?orders=3`): a box for a whole number.
    ///
    /// ```ignore
    /// table.filter(Customer::orders).at_least()
    /// ```
    ///
    /// # Panics
    ///
    /// When the filter just named isn't one of a has-many or many-to-many.
    #[must_use]
    #[track_caller]
    pub fn at_least(mut self) -> Self {
        self.last_to_many_filter("counts").kind = filter::FilterKind::AtLeast;
        self
    }

    /// The filter just named, which `what` changes: one of a has-many or many-to-many.
    #[track_caller]
    fn last_to_many_filter(&mut self, what: &str) -> &mut filter::FilterSpec {
        let model = M::META.name;
        match self.filters.last_mut() {
            Some(spec) if matches!(spec.relation, Some(filter::FilterRelation::Many { .. })) => spec,
            Some(spec) => panic!(
                "Navis: the table of `{model}` {what} in its filter `{}`, which isn't a has-many or many-to-many",
                spec.name
            ),
            None => panic!("Navis: the table of `{model}` {what} in a filter before naming one"),
        }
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

/// Stops at start when the page sizes of a table or the panel (`whose`) are none, hold a size
/// of no rows or more than "All" shows, or leave out the size a page starts with.
#[track_caller]
pub(crate) fn pages_checked(owner: &str, whose: &str, sizes: &[PageSize], first: Option<u64>) {
    assert!(
        !sizes.is_empty(),
        "Navis: the {whose} of `{owner}` offers no page size; name at least one, or `.paginated(false)`"
    );
    for size in sizes {
        if let PageSize::Rows(rows) = size {
            assert!(
                (1..=list::ALL_ROWS).contains(&u64::from(*rows)),
                "Navis: the {whose} of `{owner}` offers pages of {rows} rows; a page holds 1 to {} rows, or `PageSize::All`",
                list::ALL_ROWS
            );
        }
    }
    if let Some(first) = first {
        assert!(
            sizes.iter().any(|size| size.rows() == first),
            "Navis: the {whose} of `{owner}` starts with pages of {first} rows, which isn't one of its page sizes {sizes:?}"
        );
    }
}

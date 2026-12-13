//! An example plugin for Navis: a column kind that shows how many of a thing are left, red when
//! none are, amber when few, and a filter of the rows with few or none left. It uses only the
//! panel's public API, as any plugin does.
//!
//! ```ignore
//! use navis_stock_level::{StockLevelColumns, StockLevelFilters};
//!
//! table.column(Product::stock).stock_level(5)
//! table.filter(Product::stock).low_stock(5)
//! view.detail(Product::stock).stock_level(5)
//! ```
//!
//! On a column that doesn't hold whole numbers it doesn't compile.

use laravel::db::{Condition, Expr};
use laravel::model::Model;
use navis::kind::{CellContent, CellContext, CellValue, ColumnKind, FilterContext, FilterControl, FilterKind};
use navis::record_view::SingleValueCursor;
use navis::table::{ColumnCursor, FilterCursor};
use navis::{Align, Color, RecordView, Table, WholeNumber};

/// How many are left: a red badge at none, an amber one at `low` or fewer, else the number.
#[derive(Clone, Copy, Debug)]
pub struct StockLevel {
    low: f64,
}

impl StockLevel {
    /// Few is `low` or fewer.
    pub fn new(low: u32) -> Self {
        Self { low: f64::from(low) }
    }
}

impl<T: WholeNumber> ColumnKind<T> for StockLevel {
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        let Some(left) = value.as_number() else {
            return CellContent::text(value.plain());
        };
        let text = cx.number(left, 0);
        if left <= 0.0 {
            CellContent::badge(text).color(Color::Danger)
        } else if left <= self.low {
            CellContent::badge(text).color(Color::Warning)
        } else {
            CellContent::text(text)
        }
    }

    fn align(&self) -> Align {
        Align::End
    }
}

/// `.stock_level(low)` after a table's column or a record page's detail of whole numbers.
pub trait StockLevelColumns<T> {
    /// Shows the value as a [`StockLevel`], few at `low` or fewer.
    #[must_use]
    fn stock_level(self, low: u32) -> Self
    where
        T: WholeNumber;
}

impl<M: Model, C: ColumnCursor<Value = T>, T> StockLevelColumns<T> for Table<M, C> {
    fn stock_level(self, low: u32) -> Self
    where
        T: WholeNumber,
    {
        self.kind(StockLevel::new(low))
    }
}

impl<M: Model, C: SingleValueCursor<Value = T>, T> StockLevelColumns<T> for RecordView<M, C> {
    fn stock_level(self, low: u32) -> Self
    where
        T: WholeNumber,
    {
        self.kind(StockLevel::new(low))
    }
}

/// A filter of the rows with few left (`?stock=few`), none left (`?stock=out`), or either
/// (`?stock=few,out`); few is `low` or fewer.
#[derive(Clone, Copy, Debug)]
pub struct LowStock {
    low: i64,
}

impl LowStock {
    /// Few is `low` or fewer.
    pub fn new(low: u32) -> Self {
        Self { low: i64::from(low) }
    }
}

/// What a [`LowStock`] filter asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Left {
    Few,
    None,
    /// Few or none.
    Either,
}

impl<T: WholeNumber> FilterKind<T> for LowStock {
    type Chosen = Left;

    fn read(&self, text: &str) -> Option<Left> {
        let few = text.split(',').any(|part| part.trim() == "few");
        let out = text.split(',').any(|part| part.trim() == "out");
        match (few, out) {
            (true, true) => Some(Left::Either),
            (true, false) => Some(Left::Few),
            (false, true) => Some(Left::None),
            (false, false) => None,
        }
    }

    fn write(&self, chosen: &Left) -> String {
        match chosen {
            Left::Few => "few",
            Left::None => "out",
            Left::Either => "few,out",
        }
        .to_owned()
    }

    fn condition(&self, column: Expr, chosen: &Left, _: &FilterContext<'_>) -> Option<Condition> {
        Some(match chosen {
            Left::Few => column.clone().gt(0) & column.le(self.low),
            Left::None => column.le(0),
            Left::Either => column.le(self.low),
        })
    }

    fn control(&self, chosen: Option<&Left>, cx: &FilterContext<'_>) -> FilterControl {
        let ticked: &[&str] = match chosen {
            Some(Left::Few) => &["few"],
            Some(Left::None) => &["out"],
            Some(Left::Either) => &["few", "out"],
            None => &[],
        };
        FilterControl::choices([("few", cx.text("Few left")), ("out", cx.text("None left"))]).ticked(ticked)
    }

    fn chip(&self, chosen: &Left, cx: &FilterContext<'_>) -> String {
        match chosen {
            Left::Few => cx.text("Few left"),
            Left::None => cx.text("None left"),
            Left::Either => format!("{}, {}", cx.text("Few left"), cx.text("None left")),
        }
    }
}

/// `.low_stock(low)` after a table's filter of a column of whole numbers.
pub trait StockLevelFilters<T> {
    /// Filters by a [`LowStock`], few at `low` or fewer.
    #[must_use]
    fn low_stock(self, low: u32) -> Self
    where
        T: WholeNumber;
}

impl<M: Model, C: FilterCursor<Value = T>, T> StockLevelFilters<T> for Table<M, C> {
    fn low_stock(self, low: u32) -> Self
    where
        T: WholeNumber,
    {
        self.kind(LowStock::new(low))
    }
}

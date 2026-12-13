//! An example plugin for Navis: a column kind that shows how many of a thing are left, red when
//! none are, amber when few. It uses only the panel's public API, as any plugin does.
//!
//! ```ignore
//! use navis_stock_level::StockLevelColumns;
//!
//! table.column(Product::stock).stock_level(5)
//! view.detail(Product::stock).stock_level(5)
//! ```
//!
//! On a column that doesn't hold whole numbers it doesn't compile.

use laravel::model::Model;
use navis::kind::{CellContent, CellContext, CellValue, ColumnKind};
use navis::record_view::SingleValueCursor;
use navis::table::ColumnCursor;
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

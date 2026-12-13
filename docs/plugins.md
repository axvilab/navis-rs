---
title: Writing a plugin: kinds
order: 6
---

# Writing a plugin: kinds

A plugin is a crate that adds to the panel through the same public API the panel's own parts
use. This guide adds a **kind**: how a column of a table, a detail of a record's page and a value
of a related card show a value.

The panel's own kinds work this way. `.money(Currency::USD)` is short for
`.kind(MoneyKind::new(Currency::USD))`, `.date()` for `.kind(DateKind)`, and so on for
`.money_minor(..)`, `.numeric(..)`, `.date_time()`, `.time()`, `.since()` and `.badge()`:
they are in `navis::kind`, beside the trait a plugin implements.

## A kind

A kind is a value that implements `ColumnKind<T>` for the types `T` of the columns it can show.
Its `show` gets the value as the database gave it, a `CellValue`, and gives back what the cell
shows: text, a badge, an icon, or a block of the panel's own. The cell keeps everything else the
column says: its link, tooltip, icon before the value, copy button and helper.

```rust
use navis::kind::{CellContent, CellContext, CellValue, ColumnKind};
use navis::{Align, Color, WholeNumber};

/// How many are left: a red badge at none, an amber one at `low` or fewer.
pub struct StockLevel {
    low: f64,
}

impl StockLevel {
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
```

`T: WholeNumber` is what the kind shows: on a column of whole numbers `.kind(StockLevel::new(5))`
compiles, on a column of text it doesn't, and the error names what is missing. The value traits
of `navis::value` (`Numerical`, `WholeNumber`, `Dated`, `Timed`, `Textual`) fit most kinds; a
kind for one type names it, `impl ColumnKind<GeoPoint> for Pin`.

`CellContext` writes values as the panel does, in the reader's language: `cx.number(..)`,
`cx.money(..)`, `cx.date(..)`, `cx.date_time(..)`, `cx.time(..)`, `cx.since(..)`, and
`cx.text(..)` for the plugin's words. `align` says where a table's cell puts the value; amounts
read down a column sit at the end. An empty value shows the column's placeholder and never
reaches the kind.

## Its option

An application may write `.kind(StockLevel::new(5))`. A plugin usually adds an option of its
own, as a trait for the table and the record page, with the type's bound on the method, so a
mistake gets the value trait's message:

```rust
use laravel::model::Model;
use navis::record_view::SingleValueCursor;
use navis::table::ColumnCursor;
use navis::{RecordView, Table};

pub trait StockLevelColumns<T> {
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
```

The application imports the trait and names the option after a column or a detail:

```rust
fn table(table: Table<Product>) -> Table<Product> {
    table.column(Product::name).column(Product::stock).stock_level(5)
}
```

A record's page shows a value as the table's column of it does, so the column's kind shows on
the page too; a detail's own `.kind(..)` or option wins there.

## Where it shows

One renderer draws a cell in a table's row, on a record's page and on a related card, so a kind
looks the same in all three. A kind is kept once per column, when the panel starts, and shows a
cell with one call: no query and no work per request beyond its own.

A whole example plugin, `navis-stock-level`, is in the repository's `examples/` folder; the demo
uses it on its products.

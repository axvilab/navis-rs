---
title: Writing a plugin: kinds
order: 6
---

# Writing a plugin: kinds

A plugin is a crate that adds to the panel through the same public API the panel's own parts
use. This guide adds a **kind**: how a column of a table, a detail of a record's page and a value
of a related card show a value, what a table's filter asks for, and how a form's field is edited.

The panel's own kinds work this way. `.money(Currency::USD)` is short for
`.kind(MoneyKind::new(Currency::USD))`, `.date()` for `.kind(DateKind)`, and so on for
`.money_minor(..)`, `.numeric(..)`, `.date_time()`, `.time()`, `.since()`, `.image()`,
`.swatch()` and `.badge()`: they are in `navis::kind`, beside the trait a plugin implements.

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
of `navis::value` (`Numerical`, `WholeNumber`, `Dated`, `Timed`, `Textual`, `FilePath`) fit most kinds; a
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

## Filter kinds

A filter's kind says what a table's filter asks for: how it reads what it is set to from the
list's address, writes it back, narrows the list, and what its form and chip show. It is a value
that implements `FilterKind<T>` for the types `T` of the columns it can filter. The panel's own
filters are kinds too: `ChoiceFilter` for an enum, `YesNoFilter` for `bool`, `DateRangeFilter`,
`NumberRangeFilter`, `TextFilter`, and `MoneyKind` and `MinorMoneyKind`, which a filter takes
from its column's money.

```rust
use laravel::db::{Condition, Expr};
use navis::WholeNumber;
use navis::kind::{FilterContext, FilterControl, FilterKind};

/// The rows with `low` or fewer left: `?stock=low`.
pub struct LowStock {
    low: i64,
}

impl<T: WholeNumber> FilterKind<T> for LowStock {
    type Chosen = bool;

    fn read(&self, text: &str) -> Option<bool> {
        (text == "low").then_some(true)
    }

    fn write(&self, _: &bool) -> String {
        "low".to_owned()
    }

    fn condition(&self, column: Expr, _: &bool, _: &FilterContext<'_>) -> Option<Condition> {
        Some(column.le(self.low))
    }

    fn control(&self, chosen: Option<&bool>, cx: &FilterContext<'_>) -> FilterControl {
        FilterControl::choices([("low", cx.text("Few left"))]).ticked(chosen.map(|_| "low"))
    }

    fn chip(&self, _: &bool, cx: &FilterContext<'_>) -> String {
        cx.text("Few left")
    }
}
```

- `read` gets the filter's text from the address, `?stock=low`, and says what the filter is set
  to, its `Chosen`; `None` leaves the list unfiltered by it. The two boxes of a range arrive
  joined, `from..to`, so a form without the script works the same. `write` gives the text back:
  a list's address is readable and can be bookmarked.
- `condition` gets the column as the framework's `Expr` and returns the framework's `Condition`,
  as application code writes them. The list adds it to its one query: a filter adds no query
  of its own.
- `control` says which form the panel draws: `FilterControl::choices(..)` with `.ticked(..)`,
  `yes_no(..)`, `range(RangeOf::Number)` or `range(RangeOf::Date)` with `.between(..)`, or
  `text(..)`; `.prefix(..)` and `.suffix(..)` go beside a range's boxes. Values to tick apply at
  once, a range when the user is done with both ends, a text once typing pauses.
- `chip` is what the filter's chip says. A filter of choices shows as many of the ticked as fit
  and counts the rest; the chip's words are then its tooltip.

`FilterContext` writes values as the panel does (`cx.number(..)`, `cx.money(..)`, `cx.date(..)`,
`cx.text(..)`) and has the panel's time zone, whose days a range of dates counts.

An application writes `.filter(Product::stock).kind(LowStock { low: 5 })`; on a column that
doesn't hold whole numbers it doesn't compile. A plugin adds its option as for a column, on a
table after a filter:

```rust
use navis::table::FilterCursor;

pub trait StockLevelFilters<T> {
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
        self.kind(LowStock { low: i64::from(low) })
    }
}
```

```rust
fn table(table: Table<Product>) -> Table<Product> {
    table.column(Product::name).filter(Product::stock).low_stock(5)
}
```

A kind is kept once per filter, when the panel starts. What a filter is set to is read once a
request, for the list, its chip and its form.

## Field kinds

A field's kind says how a form edits a field: the control it is edited with, what the control
starts with, and how what was sent is read before the application's input struct reads it. It
is a value that implements `FieldKind<T>` for the types `T` of the fields it can edit. The
panel's own fields are kinds too: `.textarea()` is `.kind(TextareaKind::new(4))`, `.markdown()`
is `.kind(MarkdownKind)`, `.money(..)` and `.money_minor(..)` are `MoneyKind` and
`MinorMoneyKind`, the same values a column and a filter take, and a field of text, a number, a
date, a time or a yes or no takes the kind of its type unless it names one.

```rust
use navis::WholeNumber;
use navis::kind::{Control, FieldContext, FieldKind, Sent};

/// A count typed as people write it, `1,200` or `1 200`, with "pcs" after the box.
pub struct StockCount;

impl<T: WholeNumber> FieldKind<T> for StockCount {
    fn control(&self, cx: &FieldContext<'_>) -> Control {
        Control::text().decimal_keys().suffix(cx.text("pcs"))
    }

    fn read(&self, sent: &str, cx: &FieldContext<'_>) -> Sent {
        // What groups thousands goes; the reader's decimal separator stays, and fails.
        let decimal = cx.decimal_separator();
        let digits: String = sent
            .chars()
            .filter(|c| !c.is_whitespace() && (*c == decimal || !matches!(c, ',' | '.')))
            .collect();
        if digits.is_empty() {
            return Sent::value("");
        }
        match digits.parse::<i64>() {
            Ok(count) => Sent::value(count.to_string()),
            Err(_) => Sent::invalid(cx.text("Not a number of items.")),
        }
    }
}
```

- `control` says which control the panel draws: `Control::text()`, `number()`, `textarea(rows)`,
  `checkbox()`, `select(..)` of values and their labels, `date()`, `time()`, `date_time()`,
  `password()`, or one of the browser's own boxes, `input(InputType::Color)` (also `Email`,
  `Url`, `Tel` and `Range`, a slider). `.prefix(..)` and `.suffix(..)` go inside the box,
  `.step(..)` and `.range(min, max)` set a number's or a slider's steps and ends, and
  `.decimal_keys()` is for amounts typed as people write them. The panel draws the label, the
  helper, the error under the field and what was typed when the form comes back; the control
  works without the script.
- `fill` is what the control starts with, from the record's value, a `CellValue`; the value as
  text unless the kind says, as money shows `19,99` in Ukrainian.
- `read` gets what was sent, as text, and says what the input struct gets: `Sent::value(..)`,
  `Sent::left_out()`, or `Sent::invalid(message)` when it can't be read at all. Then the form
  comes back with the message under the field and what was typed, and nothing is saved. A kind
  never writes, and the rules about what is allowed (required, at most, unique) stay the input
  struct's.

`FieldContext` has the field's name, the reader's language (`cx.text(..)`, `cx.number(..)`,
`cx.decimal_separator()`) and the panel's clock and time zone. A plugin adds its option as for
a column, on a resource's form and on a page's form after a field:

```rust
use laravel::model::Model;
use navis::form::cursor::FieldCursor;
use navis::{Form, InputForm};

pub trait StockCountFields<T> {
    #[must_use]
    fn stock_count(self) -> Self
    where
        T: WholeNumber;
}

impl<M: Model, C: FieldCursor<Value = T>, T, I> StockCountFields<T> for Form<M, C, I> {
    fn stock_count(self) -> Self
    where
        T: WholeNumber,
    {
        self.kind(StockCount)
    }
}

impl<I, C: FieldCursor<Value = T>, T, R> StockCountFields<T> for InputForm<I, C, R> {
    fn stock_count(self) -> Self
    where
        T: WholeNumber,
    {
        self.kind(StockCount)
    }
}
```

```rust
fn form(form: Form<Product>) -> Form<Product> {
    form.field(Product::stock).stock_count()
}
```

On a field that doesn't hold whole numbers it doesn't compile. Files, lists and fields that pick
related records are drawn in the panel's own way and take no kind. A kind is kept once per
field, when the panel starts.

## A copy of a record

The built-in Duplicate, `Action::replicate()`, is made of public parts a plugin or an
application uses on its own: the address of a copy, `url::replicate::<R>(&record)`, which opens
the form for a new record of `R` filled from the record, `.except(..)` to leave columns out of
it, and `Permission::Replicate`, which allows an action where the policy allows creating a record
and viewing this one. A row action's `.link(..)` leads to an address of its record:

```rust
fn actions(actions: Actions<Product>) -> Actions<Product> {
    actions.row(
        Action::new("copy")
            .label("Duplicate")
            .icon(Icon::Copy)
            .permission(Permission::Replicate)
            .link(|product: &Product| url::replicate::<CopiedProducts>(product).except([Product::name])),
    )
}
```

The address works anywhere a link does, `Button::link(..)` on a page or `Done::redirect(..)`,
for any resource that creates records: the form asks the policy again, and saving it is creating
a record like any other, through the store's input struct.

A whole example plugin, `navis-stock-level`, is in the repository's `examples/` folder, with a
column kind, a filter kind and a field kind; the demo uses all three on its products.

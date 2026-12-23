---
title: Columns
summary: Choose the columns of a Navis table and how each shows its value, as money, a badge, a date or a picture.
order: 1
---

# Columns

Without `fn table` a resource's list shows every column of the model; `updated_at` waits hidden behind
the "Columns" button. Name the ones you want, in your order:

```rust
fn table(table: Table<Shipment>) -> Table<Shipment> {
    table
        .column(Shipment::number)
        .searchable()
        .sortable()
        .copyable()
        .helper(|shipment: &Shipment| format!("To {}", shipment.port))
        .column(Shipment::supplier)
        // …
}
```

![A list of shipments with badges, money, a total and tabs](images/table-light.png)

A method is about the column before it. One that doesn't fit the column's type doesn't compile.

## A relation

`Shipment::supplier` is a relation, not a column, and shows the supplier's title as a link. The resource names it
in `relations(supplier)`. [Relations](../relations.md#columns) has the rest: another column of the related record, counts
and sums.

## A value as a badge

```rust
.column(Shipment::status)
.badge()
.color_for(ShipmentStatus::AtSea, Color::Info)
.color_for(ShipmentStatus::Delivered, Color::Success)
.color_for(ShipmentStatus::Lost, Color::Danger)
.icon_for(ShipmentStatus::AtSea, Icon::Ship)
```

An enum's values show in words. Filters and forms use the same words, colours and icons. Text and numbers show
exactly as they are.

`.color_by(..)` works the colour out from the row, for a value that has too many to list:

```rust
.column(Shipment::crates)
.badge()
.color_by(|shipment: &Shipment| match shipment.crates {
    500.. => Color::Danger,
    100..500 => Color::Warning,
    _ => Color::Neutral,
})
```

## Code

```rust
.column(Shipment::number)
.code(CodeLanguage::Text)
```

`.code(..)` shows text in a fixed-width font. `CodeLanguage::Text` is the font alone, for a number, a path or a class
name; `CodeLanguage::Sql` and the others colour the text by its language.

## Money and numbers

```rust
.column(Shipment::total_cents)
.label("Total")
.money_minor(Currency::USD)
```

`.money_minor(..)` is for cents and `.money(..)` for whole amounts.

## Dates

A date shows in the language's own format. For a moment there is also `.date()`, `.time()`, and `.since()`
for "3 days ago". `.placeholder(..)` says something in place of an empty value:

```rust
.column(Shipment::sent_on)
.sortable()
.placeholder("Not yet")
```

## Changed in place

`.editable()` lets a user change the value without opening the form:

```rust
.column(Shipment::crates)
.editable()
```

The cell is saved by the form's own rules, so the form needs that field too.

## Out of sight at first

```rust
.column(Shipment::is_insured)
.label("Insured")
.hidden_by_default()
```

A button above the table lists the columns, and each user chooses which to see. `.toggleable()` is for a column that
starts shown and may be hidden.

## All the settings

| Method | What it does |
|---|---|
| `.label("Total")` | another heading |
| `.helper(..)` | a second line under the value |
| `.tooltip(..)` | words where the pointer rests |
| `.link(..)` | makes the value a link |
| `.copyable()` | a button that copies the value |
| `.badge()`, `.color_for(..)`, `.color_by(..)`, `.icon_for(..)` | a badge, colours, icons |
| `.code(..)` | code in its colours, or a fixed-width font |
| `.image()`, `.round()` | a picture by its path |
| `.swatch()` | a colour as a dot |
| `.limit(..)`, `.wrap()` | cut long text, or let it go on over lines |
| `.width(..)`, `.align(..)` | its width and its side |
| `.visible_from(Screen::Laptop)` | only on windows at least that wide |
| `.allowed(..)` | only for some users |

[Tables in detail](../tables.md) describes each with its exceptions.

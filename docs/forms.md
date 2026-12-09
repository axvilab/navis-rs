---
title: Forms
order: 2
---

# Forms

A resource with an input struct has a form, generated from the struct: a field for each of its
fields, drawn by its type. `fn form` changes it. Saving goes through the struct, so its
`#[validate]` rules decide what is kept, and their messages show under the fields.

The examples on this page use the products of a shop; see [Relations](relations.md) for its
models.

```rust
fn form(form: Form<Product>) -> Form<Product> {
    form.columns(Columns::Two)
        .field(Product::name)
        .field(Product::sku)
        .suffix_action(Action::new("Generate a SKU").icon(Icon::WandSparkles).run_form(
            async |_product: Option<Product>, form: Values<Product>| {
                let Some(category) = form.text(Product::category) else {
                    return Ok(Done::invalid(Product::category, "Choose a category first."));
                };
                let letters: String = category.chars().take(3).collect();
                Ok(Done::set(Product::sku, format!("{}-001", letters.to_uppercase())))
            },
        ))
        .field(Product::category)
        .searchable()
        .field(Product::status)
        .section("Price and dates")
        .columns(Columns::Three)
        .field(Product::price_cents)
        .label("Price")
        .money_minor(Currency::USD)
        .field(Product::released_on)
        .label("Released")
        .field(Product::sale_ends_at)
        .label("Sale ends")
        .section("Where it shows")
        .field(Product::collections)
        .wide()
}
```

## Columns

Fields lie on a grid of one to four columns, two by default. The nearest setting wins:

- the panel's, for every form:

  ```rust
  Panel::<User>::new()
      .form_columns(Columns::Three)
  ```

- a form's `.columns(..)`, before its first field;
- a section's `.columns(..)`, right after `.section(..)`;
- a field's `.span(..)` takes several columns of its section, and `.wide()` the whole row.

A field spanning more columns than its section has stops the application at start, as does
`.columns(..)` after a field. The grid follows the form's own width, so a form in a dialog or a
drawer, or on a narrow window, has fewer columns: two below about 48rem, one below 30rem. The
forms of actions follow the same settings.

A block (see the pages guide) may sit among the fields, before the field named next, the whole
row wide unless it says otherwise:

```rust
form.field(Product::name)
    .block(Callout::new("Prices include tax"))
    .field(Product::price_cents)
```


## Dialogs and changes not saved

A form that opens in a dialog or a drawer (`.create_in(Place::Modal)`, `.edit_in(Place::Drawer)`)
closes on Escape, its close button, Cancel, or a click on the dimmed page beside it. Leaving a
form with changes not saved asks first: closing its dialog asks in the panel's own question,
whether to close without saving; a link in the panel, whether to leave; reloading the page or
closing the tab, in the browser's own words. Nothing asks when nothing changed, or once the
form is saved; a form sent back with what is wrong counts as changed. Without the script nothing
asks, and every form still works.

Both are on by default. The nearest setting wins: a form's `.close_on_click_away(false)` and
`.warn_unsaved(false)`, an action's form's, or the panel's, for every form:

```rust
Panel::<User>::new().close_on_click_away(false).warn_unsaved(false)
```

## Selects with search

A select of more than ten values, in a form or a filter, is a list with a search box drawn over
the browser's own select. `.searchable()` asks for it whatever the number of values. The
values show in words, with the icons and colours the table's column of the same name gives them.

A list of an enum's values (`Vec<Category>`) is boxes to tick up to seven values, and a select of
several with search above that or with `.searchable()`. Its picked values are chips; when there
are more than the panel's `chip_values` (two by default), the field shows that many and a "+N"
button that shows the rest. The select's list ticks the values picked and puts them first.

The browser's select stays in the page and is what the form sends, so the form works the same
without the script.

## Dates and times

A date, a time of day or a moment is the browser's own box, with a button beside it that opens a
calendar: month and day names in the panel's language, the language's twelve- or 24-hour clock,
"Today" or "Now" on the panel's clock, and "Clear". The keyboard works in it: the arrows between
days, Page Up and Page Down for the month before and after, Enter to pick, Escape to close.

The week starts on the day the language's region starts it (Monday in Ukrainian, Sunday in US
English). The panel may set it for every language:

```rust
.first_day(Weekday::Monday)
```

A moment (`Timestamp`) is shown and typed on the panel's clock (its `.timezone(..)`) and saved
in UTC. Without the script the box is the browser's own and takes typing.

## Money

`.money_minor(Currency::USD)` edits an amount held in cents (`.money(..)` for whole units). The
box shows the currency's code (`USD`) on the side the language writes it, and the amount with the
language's decimal separator; people may type it their own way (`1 234,50`), and the form
reads it back in the currency's own decimals.

## Fields' actions

`.suffix_action(..)` and `.prefix_action(..)` put an action's button in a field's box. It runs
with the record (none in a new record's form) and what the form holds as typed:

- `Done::set(column, value)` fills a field, as the column's own type; nothing is saved;
- `Done::invalid(column, message)` sends the form back with the message under that field, as a
  broken rule does, when the action can't run on what the form holds;
- `Done::notice(..)` shows a notice.

In the example above, the SKU generator asks for a category before it runs.

## Relations

A belongs-to's field is a picker of the related records, and a many-to-many's a field that picks
many: see [Relations](relations.md#pickers).

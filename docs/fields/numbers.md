---
title: Numbers and money
summary: Whole numbers, fractions and amounts of money in a Navis form, typed the way people write them.
order: 4
---

# Numbers and money

A whole number and a number with a fraction need nothing but their name:

```rust
.field(Voyage::crew)
.field(Voyage::distance)
.helper("In nautical miles.")
```

![Two boxes with the numbers 7 and 742.5, the second with a line of help](images/number-light.png)

| Type in the input struct | What can be typed |
|---|---|
| `i32`, `i64` and the other whole numbers | a whole number |
| `f64`, `f32` | a number with a fraction |
| `Decimal` | a number with every digit kept, typed as text |

The limits are rules of the input struct:

```rust
#[validate(between(1, 40))]
pub crew: i32,
```

## Money

Money is best kept as a whole number of cents. `.money_minor(..)` lets people type the amount itself:

```rust
.field(Voyage::freight_cents)
.label("Freight")
.money_minor(Currency::EUR)
```

![A box with EUR beside the amount 12450.00](images/money-light.png)

The column holds `1245000`. The number of decimals is the currency's own: two for the euro, none for the yen.

People may write an amount their own way, `1 234,50` or `1,234.50`: it is read by the rules of the
panel's language. What can't be read comes back as it was typed, with a message under the field.

When the column holds the amount itself, a `Decimal` or an `f64`, use `.money(..)`.

A rule such as `min_value(0)` is about the column's value, so in cents. The message names the
amount as people see it.

## In the table

The column needs the same word to show money:

```rust
.column(Supplier::credit_limit_cents)
.label("Credit limit")
.money_minor(Currency::USD)
```

## When something is wrong

`.money_minor(..)` on text doesn't compile:

```text
error[E0277]: `String` isn't a whole number
   |     .column(Product::name).money_minor(Currency::USD)
   |                            ^^^^^^^^^^^ needs a column or field of whole numbers
```

---
title: Dates and times
summary: A date, a time of day or a moment in a Navis form, typed or picked in a calendar, on the panel's clock.
order: 5
---

# Dates and times

The type says what is asked for:

```rust
pub departs_on: Date,
pub boards_at: Option<Time>,
pub arrives_at: Option<Timestamp>,
```

```rust
.field(Voyage::departs_on)
.field(Voyage::boards_at)
.field(Voyage::arrives_at)
```

![A date, a time and a date with a time, each with a button beside it](images/dates-light.png)

| Type | Field |
|---|---|
| `Date` | a date |
| `Time` | a time of day |
| `Timestamp` | a date with a time |

Each can be typed, or picked with the button beside it:

![A calendar open under the field, with Today and Clear](images/calendar-light.png)

The months and days are named in the panel's language, and the clock has twelve or 24 hours as the language
does. The arrow keys move between days, Page Up and Page Down between months, Enter picks and Escape
closes.

## Time zones

A `Timestamp` is saved in UTC, and shown and typed on the panel's clock, its `.timezone(..)`. So 14:20 typed in
a panel on Warsaw's time in summer is saved as 12:20 UTC. A `Date` and a `Time` have no zone and are kept as
typed.

## The first day of the week

It follows the language: Monday in Ukrainian, Sunday in English. The panel can set it for every language:

```rust
.first_day(Weekday::Monday)
```

## Limits

Rules on the input struct, as for any field. Without the script the browser's own box is there, and the rules
hold all the same.

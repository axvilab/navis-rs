---
title: Settings every field has
summary: Labels and help, width, fields shown on a condition, kept from some users or locked after creation, and buttons inside a field.
order: 9
---

# Settings every field has

These follow any field, whatever its type.

## Its words

```rust
.field(Booking::guest)
.label("Guest's name")
.placeholder("As in the passport")
```

Without `.label(..)` a field is called by its column: `partner_since` is "Partner since". `.helper(..)` puts a line
under the field:

![Two fields: Reference with a line of help and a button, and Guest's name with a hint](images/settings-help-light.png)

## Its width

Fields stand in two columns. `.wide()` gives one the whole row:

```rust
.field(Booking::notes)
.textarea()
.wide()
```

A form, a section or the whole panel can have another number of [columns](../forms.md#columns).

## Shown on a condition

A reason is needed only once the booking is cancelled:

```rust
.field(Booking::reason)
.visible_when(Booking::status, BookingStatus::Cancelled)
```

![Status Cancelled and under it the field Reason](images/settings-condition-light.png)

The field comes and goes as the status changes. While it is hidden, nothing is saved from it. So the input
struct must do without it, and its rule names the same condition:

```rust
#[validate(required_if(status, "cancelled"))]
pub reason: Sometimes<Option<String>>,
```

`Sometimes` keeps what the record had. A plain `Option` would empty it.

## Set once

A reference is chosen when the booking is made and never changes:

```rust
.field(Booking::reference)
.helper("Printed on the ticket.")
.disabled_on_edit()
```

![The reference shown but not editable](images/settings-disabled-light.png)

```rust
#[validate(required, max_length(12), unique(Booking::reference))]
pub reference: Sometimes<String>,
```

| Method | New record | Existing record |
|---|---|---|
| `.disabled_on_edit()` | typed | shown |
| `.disabled()` | shown | shown |
| `.only_on_create()` | typed | not there |
| `.only_on_edit()` | not there | typed |

A value sent for such a field by hand is dropped. The input struct must let the field be missing, with a
`Sometimes`; otherwise the application says so when it starts.

## Kept from some users

```rust
.field(Booking::deposit_cents)
.label("Deposit")
.money_minor(Currency::EUR)
.allowed(managers)
```

```rust
fn managers(cx: &PageContext<User>) -> bool {
    cx.user().is_manager()
}
```

Anyone else's form has no such field, and the record keeps its value when they save it. The table's column
is a separate matter: add `.allowed(managers)` there too.

## A button inside the field

An action can fill the field:

```rust
.suffix_action(Action::new("Make a reference").icon(Icon::WandSparkles).run_form(
    async |_booking: Option<Booking>, _form: Values<Booking>| {
        Ok(Filled::set(Booking::reference, laravel::str::random(8).to_uppercase()))
    },
))
```

It gets the record, when there is one, and what the form holds at that moment. `Filled::set(..)` fills a field and
saves nothing; `Filled::invalid(..)` shows a message under one. `.prefix_action(..)` puts the button before the
text.

## Checked while typing

Errors show when the form is sent. To show each as soon as the user leaves the field, turn on
[`.precognitive(true)`](../forms.md#fields-checked-as-they-are-filled-in) for the form.

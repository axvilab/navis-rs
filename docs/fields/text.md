---
title: Text
summary: A line of text, a box of several lines, Markdown with a preview and suggestions in a Navis form.
order: 3
---

# Text

A `String` is a line of text. Two methods make it longer: `.textarea()` and `.markdown()`.

```rust
.field(Voyage::name)
.placeholder("Where from and where to")
.autofocus()
```

![A line of text called Name](images/text-light.png)

- `.placeholder(..)` is shown while the field is empty.
- `.autofocus()` starts the cursor here when the form opens. One field of a form can have it.

What may be typed is up to the input struct's rules:

```rust
#[validate(required, max_length(80))]
pub name: String,
```

An `Option<String>` may be left empty, and then holds `None`.

## Suggestions

Texts offered as the user types. Any other text may still be typed:

```rust
.field(Voyage::port)
.suggestions(["Gdansk", "Odesa", "Rotterdam"])
```

When only these are allowed, use [an enum](choices.md#a-select) instead.

## Several lines

```rust
.field(Voyage::cargo)
.textarea()
```

![A box with three lines of text](images/textarea-light.png)

The box grows with the text.

## Markdown

```rust
.field(Voyage::report)
.markdown()
```

![A Markdown editor with its buttons and the words Write and Preview above the text](images/markdown-light.png)

The field takes the form's whole width. The buttons put marks around the chosen words, and so do
Ctrl+B, Ctrl+I, Ctrl+K and Ctrl+E; Enter in a list starts the next item.

"Preview" shows the text as the record's page will. On a window as wide as a laptop's there is "Side by
side" too, though not in a dialog.

The panel cleans what it shows: a script, a style or a form typed into the text never reaches the page.
The column keeps the Markdown as it was typed. On a page of your own, clean it there too.

## Passwords

A field of the framework's `Password` is typed hidden and never filled in from the record. So is a `String`
whose name ends in `password`.

In the form for a record a password left empty isn't sent. Make the field a `Sometimes<..>`, and the old one
stays; otherwise it has to be typed each time.

## When something is wrong

`.textarea()` on a number doesn't compile:

```text
error[E0277]: `i64` isn't text
   |     .field(Order::total_cents).textarea()
   |                                ^^^^^^^^ needs a column or field of text
```

`.suggestions(..)` goes with one line of text. After `.textarea()` it stops the application when it starts.

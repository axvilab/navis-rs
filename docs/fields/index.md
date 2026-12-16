---
title: All fields
summary: Every field of a Navis form at a glance, which type draws it and where to read about it.
order: 1
---

# All fields

A field is a column you name. What it looks like follows from its type in the input struct, so most
fields need one line:

```rust
fn form(form: Form<Product>) -> Form<Product> {
    form.field(Product::name)
        .field(Product::is_featured)
        // …
}
```

Methods after a field change that field, up to the next `.field(..)`:

```rust
.field(Product::is_featured)
.label("Featured")
.helper("Shown on the shop's front page.")
```

![A switch called Featured with a line of help under it](images/switch-light.png)

Labels, width, conditions and the rest are in [Settings every field has](settings.md).

A method that doesn't fit the field's type doesn't compile, so the editor offers only those that
do.

## Which type draws what

| Type in the input struct | Field | Can also be |
|---|---|---|
| `String` | [a line of text](text.md) | [several lines](text.md#several-lines), [Markdown](text.md#markdown), [with suggestions](text.md#suggestions) |
| `i64`, `i32`, `f64` | [a number](numbers.md) | [an amount of money](numbers.md#money) |
| `bool` | [a switch](choices.md#a-switch) | |
| an enum | [a select](choices.md#a-select) | [with search](choices.md#with-search), [buttons](choices.md#buttons), [radio buttons](choices.md#radio-buttons) |
| `Vec` of an enum | [boxes to tick](choices.md#several-values) | a select of several |
| `Date`, `Time`, `Timestamp` | [a date, a time, or both](dates.md) | |
| `UploadedFile` | [a file or a picture](files.md) | [several](files.md#several-files), as a `Vec` |
| `Vec<String>` | [words](lists.md#words) | |
| `Vec` of a struct | [rows](lists.md#rows) | |
| `BTreeMap<String, String>` | [named values](lists.md#named-values) | |
| the key of another record | [a select of records](records.md) | with buttons to create and change one |

An `Option` around any of them makes the field optional.

## What they look like

### [Text](text.md)

![A line of text](images/text-light.png)

### [Several lines](text.md#several-lines)

![A box of several lines](images/textarea-light.png)

### [Markdown](text.md#markdown)

![A Markdown editor](images/markdown-light.png)

### [Numbers](numbers.md)

![Two numbers](images/number-light.png)

### [Money](numbers.md#money)

![An amount in euros](images/money-light.png)

### [Dates and times](dates.md)

![A date, a time and both](images/dates-light.png)

### [Switch](choices.md#a-switch)

![A switch](images/switch-light.png)

### [Select](choices.md#a-select)

![A select](images/select-light.png)

### [Select with search](choices.md#with-search)

![A select with its list open](images/select-search-light.png)

### [Buttons](choices.md#buttons)

![A row of buttons](images/buttons-light.png)

### [Radio buttons](choices.md#radio-buttons)

![Radio buttons](images/radio-light.png)

### [Boxes to tick](choices.md#several-values)

![Boxes to tick](images/checkboxes-light.png)

### [Select of several](choices.md#several-values)

![A select with chips](images/select-several-light.png)

### [File](files.md)

![A stored picture](images/file-light.png)

### [Several files](files.md#several-files)

![Two pictures as cards](images/files-light.png)

### [Words](lists.md#words)

![Words as chips](images/words-light.png)

### [Rows](lists.md#rows)

![Rows of fields](images/rows-light.png)

### [Named values](lists.md#named-values)

![Named values](images/pairs-light.png)

### [Another record](records.md)

![A select of records](images/record-light.png)

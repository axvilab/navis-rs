---
title: Choices
summary: Switches, selects with search, buttons, radio buttons and boxes to tick in a Navis form, drawn from a bool or an enum.
order: 2
---

# Choices

A yes or no, one value of an enum, or several of them. The form names the columns, and each field
is drawn from its type in the input struct. The code below is one form, shown piece by piece; here is
[the whole file](https://github.com/axvilab/navis-rs/blob/main/examples/guide/src/choices.rs).

```rust
pub is_featured: bool,
pub category: Category,
pub origin: Option<Origin>,
```

| Type in the input struct | Field |
|---|---|
| `bool` | [a switch](#a-switch) |
| an enum | [a select](#a-select), or [buttons](#buttons) or [radio buttons](#radio-buttons) when you ask |
| `Option` of an enum | the same, and it may be left empty |
| `Vec` of an enum | [boxes to tick](#several-values), or a select of several when there are many |

The enums are the framework's own, `laravel::Enum`:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Rope,
    Anchors,
    Navigation,
    Safety,
}
```

## A switch

A `bool` is a switch. Turned off it sends `false`, so the input struct needs no `Option` and no
default.

```rust
.field(Product::is_featured)
.label("Featured")
.helper("Shown on the shop's front page.")
```

![A switch with its label and a line of help](images/switch-light.png)

## A select

An enum's value is picked in a select. The values are in the order the enum lists them.

```rust
.field(Product::category)
```

![A select with the category Rope chosen](images/select-light.png)

An `Option` may be left empty; without one, the field is required and the form for a new record
starts with nothing chosen.

### With search

A select of more than ten values has a search box by itself:

```rust
.field(Product::origin)
```

![A select of countries, open, with the search for “po” finding Poland and Portugal](images/select-search-light.png)

The search looks for the words people see, so it works in every language of the panel. To have it
on a shorter select too, add `.searchable()` after the field.

## Buttons

`.buttons()` puts the values in a row with the chosen one pressed. It suits two to five short
values that people should see at once, such as a status.

```rust
.field(Product::status)
.buttons()
```

![Draft, Active and Archived as a row of buttons, Active pressed](images/buttons-light.png)

The icons come from the table: what its column gives a value, the form and the filters show too.

```rust
table
    .column(Product::name)
    .column(Product::status)
    .badge()
    .icon_for(Status::Draft, Icon::Pencil)
    .icon_for(Status::Active, Icon::CircleCheck)
    .icon_for(Status::Archived, Icon::Archive)
    .color_for(Status::Active, Color::Success)
```

On a narrow screen the row wraps.

## Radio buttons

`.radio()` lists the values under each other, for labels too long for a button.

```rust
.field(Product::delivery)
.radio()
```

![Three ways of delivery as a list of radio buttons](images/radio-light.png)

With an `Option`, both buttons and radio buttons start with "None", which leaves the field empty.
A single radio button can't be unticked, so without it there would be no way back.

## Several values

A list of an enum's values is boxes to tick:

```rust
.field(Product::finishes)
```

![Four finishes as boxes, two of them ticked](images/checkboxes-light.png)

Above seven values it becomes a select of several with search, where the picked ones are chips:

```rust
.field(Product::ships_to)
.label("Ships to")
```

![Countries picked as chips: Denmark, Norway and three more](images/select-several-light.png)

`.checkboxes()` keeps the boxes however many there are, and `.searchable()` asks for the select
below that number. The field shows two chips and a "+3" button for the rest; the panel's
`.chip_values(..)` sets how many.

The column of such a list is JSON, so the resource names the field in `json(..)` and the input
struct skips it when it fills the model:

```rust
#[navis::resource(input = StoreProduct, json(finishes, ships_to))]
```

## Choices that depend on another field

A rope is measured in millimetres, an anchor in kilograms. `.choices_for(..)` names the field to
look at and gives the values that fit it:

```rust
.field(Product::size)
.choices_for(Product::category, |category: Category| category.sizes())
```

```rust
impl Category {
    /// The sizes a product of this category comes in.
    fn sizes(self) -> Vec<Size> {
        match self {
            Self::Rope => vec![
                Size::EightMillimetres,
                Size::TwelveMillimetres,
                Size::SixteenMillimetres,
            ],
            Self::Anchors => vec![Size::FiveKilograms, Size::TenKilograms],
            Self::Navigation | Self::Safety => Vec::new(),
        }
    }
}
```

![Category Rope and under it Size 12 mm](images/fitting-choices-light.png)

Until a category is chosen, the size says what it waits for:

![Nothing chosen: the size says to choose the category first](images/fitting-choices-waiting-light.png)

When the category changes, a size that no longer fits is cleared and the field says so. The save
checks it again on the server, so a size that doesn't fit is never stored, whatever was sent.

## What the values are called

A value reads as its name in words: `PickupPoint` is "Pickup point". To call it something else, or
to say it in another language, translate those words in a file such as `lang/en.json` and give it to the
panel:

```json
{
    "Eight millimetres": "8 mm",
    "Twelve millimetres": "12 mm",
    "Sixteen millimetres": "16 mm",
    "Five kilograms": "5 kg",
    "Ten kilograms": "10 kg"
}
```

```rust
.translations(Language::En, include_str!("../lang/en.json"))
```

The table, the filters, the search and downloads use the same words.

## In other places

- The form of an [action](../actions.md) takes all of these.
- The form on [a page of your own](../pages.md) takes them too, except for `.searchable()` and
  `.choices_for(..)`.
- A table's [filter](../tables.md) of an enum is a select by itself, with search above ten values.
- Choosing one of your records instead of a fixed value is a [relation](../relations.md#pickers).
- Every field works without JavaScript: the selects are the browser's own underneath.

## When something is wrong

Most mistakes don't compile. `.radio()` on a list of values:

```text
error[E0277]: `laravel::db::Json<Vec<Finish>>` isn't one value of several choices
   |     form.field(Product::finishes).radio()
   |                                   ^^^^^ needs a field that holds one choice
```

It holds several, so it takes `.checkboxes()`.

What the types can't tell stops the application when it starts, with the field's name:

```text
Navis: the form of `Product` shows `name` with `.radio()`, which has no fixed
choices: it takes an enum's value, or a field kind that draws `Control::select(..)`
```

`name` is text; only an enum has values to lay out.

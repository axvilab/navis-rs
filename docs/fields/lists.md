---
title: Lists
summary: Words, rows with several fields and named values in a Navis form, all kept in a JSON column.
order: 7
---

# Lists

Three kinds of list are drawn from their type alone, so the form only names them. Each is kept in a JSON
column of the model:

```rust
pub tags: Json<Vec<String>>,
pub contents: Json<Vec<KitItem>>,
pub specs: Json<BTreeMap<String, String>>,
```

The input struct holds the same without `Json`.

## Words

```rust
#[validate(max_items(8), distinct, each(max_length(24)))]
pub tags: Vec<String>,
```

```rust
.field(Kit::tags)
```

![Three words as chips and a box that says Type and press Enter](images/words-light.png)

Enter or a comma adds the word, and Backspace in the empty box takes the last one back. Words pasted with
commas between them are added one by one. A comma inside brackets belongs to the word: `lock("report", 120)`
stays whole.

Words that may hold commas are split at something else:

```rust
.field(Recipe::terms)
.split_keys([SplitKey::Text(";;")])
```

There are `Comma`, `Space`, `Tab`, `Char(';')` and `Text(";;")`, and `[SplitKey::Enter]` leaves Enter alone.
Enter adds a word with any of them, and pasted lines are words of their own.

Rules inside `each(..)` are about one word, and the others about the whole list.

## Rows

A `Vec` of a struct of your own is a row of fields for each item:

```rust
#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize, laravel::db::Json)]
pub struct KitItem {
    #[validate(required, max_length(60))]
    pub item: String,
    #[validate(min_value(1))]
    pub quantity: i64,
    pub spare: bool,
}
```

```rust
#[validate(max_items(20))]
pub contents: Vec<KitItem>,
```

```rust
.field(Kit::contents)
```

![Two rows with an item, a quantity and a box to tick, and a button to add a row](images/rows-light.png)

Rows can be added, removed and moved. What is wrong with one shows in its own row.

The rows live inside this record. When each should be a record of its own, such as an order's lines, write
[the related records in this form](../relations.md#records-written-in-the-parents-form).

## Named values

A map asks for a name and a value:

```rust
#[validate(each(max_length(60)))]
pub specs: BTreeMap<String, String>,
```

```rust
.field(Kit::specs)
```

![Two named values, Breaking load and Weight](images/pairs-light.png)

A `BTreeMap` keeps its names in alphabetical order, so these rows have no buttons to move them.

## Values of an enum

A `Vec` of an enum is [boxes to tick](choices.md#several-values).

---
title: Another record
summary: Choose a related record in a Navis form, with search, and create or change it without leaving the form.
order: 8
---

# Another record

A kit has a supplier. The model says so with a relation:

```rust
#[belongs_to]
pub supplier: BelongsTo<Supplier>,
```

The input struct holds the key, `pub supplier_id: i64`, and the resource names the relation:

```rust
#[navis::resource(input = StoreKit, files(photo, gallery), relations(supplier))]
```

The form names the relation too. The supplier needs [a resource of its own](../start/first-resource.md),
which gives the records their titles:

```rust
.field(Kit::supplier)
.options(|suppliers| suppliers.filter(Supplier::is_active.eq(true)))
.creatable(true)
.editable(true)
```

![A select with the supplier Baltic Ropeworks, a pencil and a plus beside it](images/record-light.png)

- `.options(..)` narrows the records offered, as a query.
- `.creatable(true)` adds the plus: a new supplier is made over this form, then chosen in it.
- `.editable(true)` adds the pencil, which changes the chosen one.

Both buttons show only to users who may do that.

## How many there are

The field follows the number of records by itself:

| Records | Field |
|---|---|
| up to 10 | the browser's own select |
| up to 50 | a select with search |
| more | a search that asks the server as the user types |

## What can be saved

A record the field wouldn't offer this user is refused, even when its key is sent by hand. Nothing is
written then, and the field says to choose one of the offered records.

An `Option<i64>` key may be left empty.

## Further

- [Several records at once](../relations.md#many-to-many-in-forms), such as a product's collections.
- [Records that fit another field](../forms.md#options-that-fit-another-field), such as the addresses of the
  chosen customer.
- [Titles of your own](../relations.md#pickers) for the records in this field.

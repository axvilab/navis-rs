---
title: Importing a file
summary: Records added and changed from a CSV file, each row through the resource's form.
order: 4
---

# Importing a file

```rust
.import_csv(Import::new())
```

The table gets an "Import" button for users who may create its records. Every row of the file is saved through the
resource's form: the same rules, policy and hooks as a form typed by hand. There is no table to add and no queue to
run.

## What the user sees

**The file.** A CSV file of up to 10,000 rows and 10 MB. It may come from an old spreadsheet: its encoding and separator
are found, and can be changed.

**Its columns.** Each field of the form with the column it takes and the first values there. Columns named as the
fields are found by themselves.

![The fields of a product beside the columns of a file, with the first values of each](images/import-columns-light.png)

**The check.** Every row is checked, and nothing is written yet. The user sees how many rows are ready, and what is
wrong with the others, line by line.

![One new row, two that change a product, and one with what is wrong in it](images/import-check-light.png)

**The end.** The good rows are saved. The others can be downloaded as a file with one more column, which says why: they
are put right there and imported again.

The page asks for the rows in portions, so a long file needs no long request. When the user closes the page, the import
waits and goes on from the same row when the page is opened again. A panel with [a bell](../pages.md#the-bell) keeps the news of
the end there.

## Changing the records there are

```rust
.import_csv(Import::new().match_by(Shipment::number))
```

A row whose number a shipment has changes that shipment, and any other row is a new one. Only the file's columns are
written: a list of numbers and totals leaves the rest as it is. An empty cell empties its field.

For a carrier's list of costs, which shouldn't add shipments:

```rust
.import_csv(Import::new().match_by(Shipment::number).update_only())
```

Match by a column no two records share. It must be a field of the form.

## How values are read

| Field | In the file |
| --- | --- |
| number, money | `1234.5`, `1 234,50`, `$1,234.50` |
| date | `2026-12-24`, `24.12.2026`, `12/24/26` |
| time | `14:30`, `2:30 PM` |
| yes or no | `yes`, `no`, `true`, `false`, `1`, `0`, or the words of the user's language |
| one of an enum | its value or its label |
| belongs-to | the title of the record |

`1,234` and `03/04/2026` can be read in two ways. When no other value of the file tells which, the page asks.

A file fills fields of one value. Files, lists of values, rows and links to many records stay as a new record's form has
them, or as the record has them.

## Unique values

A `unique` rule has to leave the record being changed alone. In a form its key is in the address; in an import it isn't,
and Navis sees to that itself when the rule is written in `rules`, as [the generator](../commands.md#a-resource) writes
it. An import with `.match_by(..)` doesn't work with the attribute's `ignore = route("key")`.

A rule checked in the resource's own `store` or `update`, with `invalid!`, runs as the row is saved: such rows are
among those not saved, not in the check.

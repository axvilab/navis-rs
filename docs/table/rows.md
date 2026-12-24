---
title: Rows, groups and totals
summary: Pages, groups of rows, sums under columns, an order of your own and a CSV download in a Navis table.
order: 3
---

# Rows, groups and totals

## How many on a page

A table shows 25 rows, and the user may pick 10, 25, 50 or 100. A table can have its own sizes:

```rust
.page_sizes([PageSize::Rows(20), PageSize::Rows(50), PageSize::All])
.per_page(PageSize::Rows(20))
```

For a very large table `.without_count()` leaves out the count of all records, which is the slow part.

## Groups

```rust
.group_rows_by(Shipment::status)
.group_rows_by(Shipment::supplier)
```

![The same shipments under headings At sea, Delivered, Lost and Packing](images/groups-light.png)

The user picks one from a menu above the table. The list opens without groups.

## Totals

```rust
.column(Shipment::total_cents)
.label("Total")
.money_minor(Currency::USD)
.sortable()
.footer_sum()
```

The sum is over every record found, not only this page, and each group has its own. There is also `.footer_avg()`,
`.footer_range()` and `.footer_count()`.

## Download

```rust
.export_csv()
```

A button downloads the list as it is shown: the same filters, order and columns, every page.

The way back is [an import](import.md).

## An order of your own

For a short list that people arrange by hand, `.reorderable_rows(..)` names a column of whole numbers that keeps the
order. Rows then have a grip to drag them by. [More about it](../tables.md#the-order-of-rows).

## Buttons of a row

Every row has buttons to open, edit and delete it, for users who may. Your own are
[actions](../actions.md).

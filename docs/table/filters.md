---
title: Search, sorting and filters
summary: Let users find records in a Navis table with search, sorting, filters and tabs.
order: 2
---

# Search, sorting and filters

## Search and sorting

Say which columns the search looks in and which headings sort:

```rust
.column(Shipment::number)
.searchable()
.sortable()
```

Without `.default_sort(..)` the newest records come first. To open the list in another order:

```rust
.default_sort(Shipment::number, Direction::Descending)
```

The panel's own search, at the top, looks in the same columns.

## Filters

```rust
.filter(Shipment::status)
.filter(Shipment::sent_on)
.filter(Shipment::supplier)
```

![The status filter open, with At sea ticked](images/filters-light.png)

The type says what a filter asks:

| Column | Filter |
|---|---|
| an enum | values to tick, with search above ten |
| `bool` | yes or no |
| a number or money | from and to |
| a date | from and to, in a calendar |
| text | words to look for |
| a relation | its records |

A set filter stays in sight as a chip. The address holds all of it, so a filtered list can be bookmarked or
sent to a colleague.

A list can [open with a filter set](../tables.md#filters-that-start-set).

## Tabs

A tab is a filter with a name, for what people look for most:

```rust
.tab("On the way", Shipment::status.eq(ShipmentStatus::AtSea))
.tab("Not sent", Shipment::sent_on.is_null())
```

It takes the same condition as a query. Each tab says how many records it holds, and "All" comes first.

`fn table` runs once, when the application starts. A condition that needs the time or the user goes to
`.tab_using(..)`, whose function runs on each visit:

```rust
.tab_using("Sent this week", async || {
    let week_ago = laravel::now().date() - 7.days();
    Ok(Shipment::sent_on.ge(week_ago))
})
.tab_using("Mine", async |cx: PageContext<User>| {
    Ok(Shipment::user_id.eq(cx.user().id))
})
```

With `.tab(..)` there, `laravel::now()` stops the start, and the message names the resource.

A tab or a filter only helps to look. What a user may see at all is decided by the resource's `fn query` and
[policy](../start/panel.md#who-may-do-what).

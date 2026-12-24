---
title: Saved views
summary: A list with its filters, order and columns under a name, opened again with one click.
order: 5
---

# Saved views

```rust
.saved_views()
```

On the panel, this gives every resource's list a "Saved views" button. Users save the list as it is shown, with its tab,
search, filters, order, groups, page size and columns, and open it again from there.

The views need a table. Make a migration and leave only this in it:

```rust
navis::views_table!();
```

![The menu of the views of the orders, with one of the user's own open and one shared with them](images/saved-views-light.png)

## What the user does with them

- **Saves** the list as it is, under a name of up to 60 characters. A list takes up to 50 views of one user.
- **Changes.** The button wears the name of the open view, and a dot once the list differs from it. The menu then offers
  to save the changes.
- **Opens the list with it.** One view may be what the list opens with. An address that says something of the list, such
  as a link with a filter, still opens what it says, and "Everything" is the whole list.

Each user has their own views. It all works without the script.

## Sharing

```rust
.share_views(|user| user.is_manager())
```

The users it says yes of can share their views. Everyone who sees the list then has them in the menu, and opens them with
what they are allowed to see: a view keeps filters, not records. A shared view is changed and deleted by its user, and
by those who may share. This turns saved views on too.

## A list without them

```rust
.without_saved_views()
```

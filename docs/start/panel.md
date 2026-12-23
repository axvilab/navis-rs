---
title: How a panel is put together
summary: The parts of a Navis panel and where each lives, from the menu and its addresses to who may do what.
order: 3
---

# How a panel is put together

A panel has four parts. Most applications need the first two.

| Part | What it is | Where it lives |
|---|---|---|
| The panel | its name, languages, look, who enters | a provider in `src/app.rs` |
| A resource | one model: its list, form and actions | a file in `src/admin/` |
| A page | anything else: numbers, charts, a form of its own | a function in `src/admin/` |
| A plugin | parts shared between applications | a crate |

Nothing has to be registered. A resource or a page is in the menu once its file is part of the application,
that is, once `src/admin/mod.rs` names it.

## The panel

Everything set on `Panel` holds for all of it:

```rust
Panel::<User>::new()
    // …
    .brand("Harbor Supplies")
```

Some you may want early:

| Setting | What it does | Without it |
|---|---|---|
| `.brand("Harbor Supplies")` | the name in the menu and on the sign-in page | Navis |
| `.path("/office")` | the panel's address; `"/"` puts it at the root of its host, beside the files of `public/` | `/admin` |
| `.languages([Language::Uk, Language::En])` | the languages users switch between | English |
| `.timezone(..)` | the clock times are shown by | UTC |
| `.theme(..)` | colours, fonts, corners | the built-in look |

The page is a sheet in a frame, which holds the menu. The frame is a dark sea blue; with a colour of
your own it takes a dark shade of it, and any other colour is one line, a light one too:

```rust
.theme(Theme::new().primary("#1f7a4d").frame("#f3f6f8"))
```

## Resources

[A resource](first-resource.md) gives a model its addresses:

| Address | What is there |
|---|---|
| `/admin/suppliers` | the list |
| `/admin/suppliers/create` | the form for a new record |
| `/admin/suppliers/1` | the record's page |
| `/admin/suppliers/1/edit` | the form for the record |

Its constants say how it stands in the menu: `ICON`, `GROUP`, `SORT`, and `LABEL` for another name.

A record is called by its `name`, `title` or a similar column. When there is none, `fn title` says what to
call it.

## Pages

A page is a function that returns blocks:

```rust
#[navis::page(icon = Icon::Gauge)]
pub async fn fleet(_cx: PageContext<User>) -> navis::Result<Page> {
    let suppliers = Supplier::query().filter(Supplier::is_active.eq(true)).count().await?;
    let voyages = Voyage::query().count().await?;

    Ok(Page::new("Fleet").add(
        Grid::new(Columns::Two)
            .add(Stat::new("Active suppliers", suppliers))
            .add(Stat::new("Voyages", voyages)),
    ))
}
```

![A page called Fleet with two numbers, and its entry in the menu](images/page-light.png)

There is no HTML to write. [Pages of your own](../pages.md) lists the blocks.

## Who may do what

There are two doors:

1. **Into the panel:** `can_access_panel` of your user, from [the installation](installation.md#say-who-may-enter).
2. **To a record:** the resource's policy, the same kind your own routes use.

```rust
#[navis::resource(input = StoreVoyage, policy = VoyagePolicy)]
```

```rust
#[policy]
impl VoyagePolicy {
    // …
    pub fn delete(_user: &User, voyage: &Voyage) -> Access {
        if voyage.arrived() {
            return Access::deny("A finished voyage stays on record");
        }
        Access::allow()
    }
}
```

The panel asks it before every button it shows and again before every change. `Access::deny(..)` shows the
button disabled, with the reason.

**Without a policy, everyone who enters the panel may do everything with the resource.** When your users
have different rights, add `.require_policies()` to the panel: it won't start while a resource has no policy.

## When it starts

The panel checks itself when the application starts: two pages at one address, a field its type can't show, a
missing resource. It stops with a message that names the place, so such a mistake doesn't wait for a user to
find it.

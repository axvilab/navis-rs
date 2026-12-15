---
title: Search
order: 7
---

# Search

The box in the top bar looks through the whole panel: the records of every resource in the menu,
the resources and the pages by their names, and whatever your own handlers add. There is nothing
to set up. Ctrl+K, Cmd+K or `/` leads to it, the results show under it as typing pauses, and Enter
opens the page with all of them, `{panel}/_search`. Without the script the box is a form that opens
that page.

## What is found

A resource is searched as its own table is: by the columns marked `.searchable()`, those of its
relations too, or, in a table without named columns, by every column of text. A table that searches
nothing takes no part.

Each user finds what they may open:

- a resource whose policy or `allowed` denies `view_any` isn't asked;
- records outside the resource's `fn query` aren't found;
- a record whose `view` is denied is left out, and not counted.

Records that hold what was typed in the first searched column, usually the one that names them, come
before the others. Five records of a resource are listed, with a link that opens its table with the same search, and
twenty-five in all. Past those the page names the tables it didn't ask, each a link. At least two
letters are looked for.

A result leads to the record's own page, to its form where records have no such page, or to the
table when the user may open neither.

## What a result says

The first line is the resource's `title`. `description` adds a second one:

```rust
#[navis::resource]
impl Resource for Shipments {
    type Model = Shipment;

    /// The panel's search shows it under the shipment's number.
    fn description(shipment: &Shipment) -> Option<String> {
        Some(format!("Sent to {} on {}", shipment.city, shipment.sent_on))
    }
}
```

Both read the record as the resource's own query gives it. One that needs a related record, such
as a customer's name, loads it there: `fn query(query: Builder<Order>, _user: &User)` returning
`query.with(Order::customer)`. Reading a relation that isn't loaded is a mistake of the code: the
resource then has no results, the log says which relation to load, and the search says that some
results could not be loaded.

## Leaving a resource out

Each pause in typing runs a query for every resource, one after another, each looking for the text
anywhere in a column, which no ordinary index helps with. Keep a large table nobody looks through
by name out of it; its own search stays:

```rust
#[navis::resource]
impl Resource for AuditLines {
    type Model = AuditLine;
    const IN_SEARCH: bool = false;
}
```

`Panel::debounce` is the pause, half a second by default. One user may search 120 times a minute.

## Results of your own

`search_using` adds what isn't a record of a resource, from an async handler; call it again for
another source.

```rust
fn panel() -> Panel<User> {
    Panel::<User>::new().search_using(async |term: SearchTerm, docs: Inject<Docs>| {
        Ok(docs
            .find(&term)
            .await?
            .into_iter()
            .map(|page| {
                SearchResult::new(page.title, page.url)
                    .icon(Icon::BookOpen)
                    .group("Help")
            })
            .collect())
    })
}
```

Its arguments are extractors, as a page's: `SearchTerm` is what was typed, trimmed, and reads as a
`&str`; `PageContext<User>` says who is searching. The handler itself gives only what that user may
see. A `RecordContext` doesn't compile here, nor a `SearchTerm` anywhere else.

`.description(..)` is the second line and `.group(..)` the heading, which is translated; the title
is shown as it is. The first ten results of each handler are shown, so let the last of a long list
lead to the rest.

A handler or a resource that fails takes nothing else with it: the others' results show, with a
word that some could not be loaded, and the error is reported.

## A panel without it

```rust
fn quiet() -> Panel<User> {
    Panel::<User>::new().without_search()
}
```

There is no box and no page then. Each table keeps its own search.

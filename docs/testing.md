---
title: Testing
order: 9
---

# Testing

`navis::testing` opens the panel in your application's tests: its lists, forms, actions and pages, as
a user of your choice. It sends the requests a browser sends, through the framework's own test
client, so your routes, policies, scopes and input structs answer as they do for a user. Nothing
is faked.

```rust
use navis::testing::PanelTesting;
```

```rust
#[laravel::test(app = create)]
async fn a_clerk_takes_orders_and_refunds_nothing(app: Application) -> laravel::Result<()> {
    let Shop { clerk, placed, paid } = shop().await?;
    let panel = app.panel_as(&clerk);

    panel
        .list::<Orders>()
        .tab("Unpaid")
        .await
        .assert_shows([&placed])
        .assert_missing([&paid])
        .assert_column_missing(Order::margin_cents);

    panel
        .create::<Orders>()
        .fill(StoreOrder::number, "A-3")
        .await
        .assert_invalid(&["total_cents"]);
    panel
        .edit::<Orders>(&placed)
        .fill(StoreOrder::note, "Call first")
        .await
        .assert_saved();

    panel.run(REFUND, &paid).await.assert_forbidden();
    panel.visit::<reports>().await.assert_forbidden();
    Ok(())
}
```

`app.panel_as(&user)` is the panel as that user sees it. `create` is the function that makes your
test application and `shop` makes the records; without `app = ..` the framework takes
`app::testing::create`. Resources, fields, columns and actions are named by their types, so a test of
a field that was renamed doesn't compile.

| Method | What it sends |
|---|---|
| `.list::<Orders>()` | opens the list |
| `.create::<Orders>()` | opens the form for a new record and sends it |
| `.edit::<Orders>(&order)` | opens the record's form and sends it |
| `.record::<Orders>(&order)` | opens the record's page |
| `.visit::<reports>()` | opens a [page of your own](pages.md) |
| `.run(REFUND, &order)` | runs a row action on a record |
| `.run_on(ARCHIVE, [&one, &two])` | runs a bulk action on several |

Each is sent when it is awaited. The answer is also the framework's `TestResponse`, with all of its
assertions: `assert_ok()`, `assert_forbidden()`, `assert_see(..)`.

## Lists

```rust
panel
    .list::<Orders>()
    .tab("Unpaid")
    .filter(Order::status, [OrderStatus::Placed])
    .filter(Order::total_cents, 10_000..)
    .await
    .assert_shows([&placed]);
```

The list opens as it opens for the user, with the tab and the filters it starts with; `.tab(..)` and
`.filter(..)` change those they name. A tab goes by its label, `"Not paid"`, or by its name in the
address, `"not-paid"`. What a filter takes depends on what it filters by:

| The filter | It takes |
|---|---|
| a choice, text, yes or no | values of the column's type: `[OrderStatus::Placed, OrderStatus::Paid]`, `["A-1"]`, `[true]` |
| numbers, dates | a range with its ends in it: `10_000..`, `..=500`, `from..=to`; money in the column's own units, cents for cents, and dates and moments as `civil::Date`s |
| a belongs-to or a many-to-many | the related records: `[&customer]` |
| a has-many | whether there are any: `[true]` or `[false]` |

`assert_shows` and `assert_missing` look at the records' keys in the rows, not at text that may
stand anywhere on the page. `assert_missing` wants the whole list on one page: where the list goes on
to others, it fails and asks you to narrow it, as the record may be on the next one.
`assert_column_missing(Order::margin_cents)` says the user's table has no such column; one they only
hid with the column manager counts as there.

## Forms

`create` and `edit` first open the form's page, then send what it holds, the way a browser does: the
record's values, what your `fn create` or `fn edit` starts with, hidden fields, an unticked box as
unticked, the rows of a has-many. `.fill(..)` changes the fields it names, so a test says only what it
is about:

```rust
panel
    .edit::<Orders>(&placed)
    .fill(StoreOrder::total_cents, 12_550)
    .fill(StoreOrder::note, "Call first")
    .await
    .assert_saved()
    .assert_notice("Saved");
```

A field is named through the input struct, which derives `navis::Fields`, and takes a value of its own
type, or of the type inside its `Option`; a `String` also takes a `&str`. The value goes into the
form as it would be typed there, so 12,550 cents are sent as `125.50`. A list of rows takes a `Vec` of
the row's struct, which derives `serde::Serialize`, and replaces the rows the form has. A field of
`UploadedFile` takes the framework's `Attachment`:
`.fill(StoreProduct::photo, Attachment::fake_image("lamp.png", 40, 40))`.

A morph-to's field is filled by its two columns, the kind and the key:
`.fill(StoreComment::commentable_type, MorphKind(kind))`. What is wrong with either is said of the key,
`assert_invalid(&["commentable_id"])`.

A field the form doesn't let this user fill in stops the test, with the names of those it does.

`assert_saved()` says the record was written and the panel went on to the next page.
`assert_invalid(&["number"])` says the form refused these fields, named as in the input struct; a
field of a row is `lines.0.quantity`. Who may not open the form gets no form to send: the answer is
then the page's own, so `assert_forbidden()` reads the same.

## Actions

An action goes by its name. Where the panel names it with a `const`, use the same one; another can
be made in the test from what the action was made with:

```rust
pub const REFUND: ActionName<Orders> = ActionName::new("refund");
```

```rust
panel.run(REFUND, &paid).await.assert_notice("Refunded");
panel.run_on(ARCHIVE, [&placed, &paid]).await.assert_notice("Archived");
```

An action that asks first is answered "yes". One with a form of its own is sent as the form opens;
`assert_invalid(..)` reads what that form refused.

Whether the user sees the action's button isn't asked: the test sends what the button would, and the
server answers, with a 403 where the user may not run it.

## When a test fails

A failed assertion points at your line and says what the page had:

```text
Navis: the list of `Orders` doesn't show `2`; it shows `1`, `3`
```

```text
Navis: expected the form to be saved

  the answer is 302 Found, to http://localhost/admin/orders/create
  `total_cents`: The Total field is required.
```

A tab, a filter or an action the panel doesn't have stops the test too, with those it has, instead of
passing on a page that ignored it.

---
title: Actions
order: 5
---

# Actions

An action is something a user runs: on one record (a row action, beside the row's edit and
delete), on the selected records (a bulk action, in the bar that shows while rows are
selected), or from a form's field. A resource lists its row and bulk actions in `fn actions`:

```rust
fn actions(actions: Actions<Product>) -> Actions<Product> {
    actions
        .row(
            Action::new("Restock")
                .icon(Icon::PackagePlus)
                .confirm("How many :title came in?")
                .run(
                    async |cx: RecordContext<User, Product>, stock: Inject<Stock>, input: Restock| {
                        stock.add(cx.record(), input.amount).await?;
                        Ok(Done::notice(cx.text("Restocked")))
                    },
                )
                .form(|form| form.field(Restock::amount).label("Boxes")),
        )
        .row(
            Action::new("Archive")
                .color(Color::Danger)
                .allowed(|cx: &RecordContext<User, Product>| {
                    cx.user().is_admin || cx.record().status == Status::Draft
                })
                .run(async |cx: RecordContext<User, Product>| {
                    let mut product = cx.into_record();
                    product.update().status(Status::Archived).await?;
                    Ok(Done::notice("Archived"))
                }),
        )
        .bulk(
            Action::new("Send the catalogue").run_many(async |cx: PageContext<User>, products: Vec<Product>| {
                let ids = products.iter().map(|product| product.id).collect();
                SendCatalogue {
                    to: cx.user().id,
                    products: ids,
                }
                .dispatch()
                .await?;
                Ok(Done::notice("The catalogue is on its way"))
            }),
        )
}
```

## Its kind

What an action is follows from its run, and is part of its type: `.run(..)` makes a row action,
`.run_many(..)` a bulk action, `.run_form(..)` a field's action. `.row(..)` takes only a row
action, `.bulk(..)` only a bulk one and a field's `.suffix_action(..)` only a field's, and an
action that never runs doesn't compile in any of them. The options of one kind exist only on it:
`.on_record()` and `.shown(..)` on a row action, before or after its `.run(..)`, and
`.policy_for_new(..)` on a field's action; on another kind they don't compile, with a message
that says why. A function that makes an action returns `impl RowAction<Product>` (or
`impl BulkAction<..>`, `impl FieldAction<..>`).

## Its name and its label

`Action::new("restock")` names the action: the name is its address and must be unique among
the resource's row actions (and among its bulk actions), in Latin letters, digits and dashes.
Its button says the name in words, "Restock", translated like any text; `.label(..)` says
something else:

```rust
Action::new("restock").label("Top up")
```

## The closure is a handler

An action's closure is written as a route's handler. Its arguments come in this order:

1. Extractors, in any order: any of the framework's (`Inject<T>`, `Authenticated<User>`,
   `Session`, ...) and the panel's contexts. `RecordContext<User, Product>` holds the record a
   row action runs on, besides the signed-in user (`cx.user()`) and their language
   (`cx.text(..)`, `cx.money(..)`, `cx.date(..)`); `PageContext<User>` holds the same without
   a record.
2. What the panel prepared, by position: for `run_many` the selected records, `Vec<Product>`;
   for `run_form` the record being edited, `Option<Product>`, and what the form holds,
   `Values<Product>`.
3. Last, when the action asks something, the application's `#[laravel::input]` struct.

A closure opened from a related list may also take the list's record, `Parent<Customer>` or
`Option<Parent<Customer>>` (see [Relations](relations.md#the-lists-record-in-a-handler)). A row
action's `cx.operation()` says what it does to its record, as the policy names it:
`Operation::Update(order)`, or `Operation::Delete(order)` with `.permission(Permission::Delete)`.

An argument that is none of these doesn't compile, and neither does a context where it doesn't
fit: `RecordContext` only in a row action's `run`, of the action's own model; `run_many` and
`run_form` get their records by position and take `PageContext`. A row action that names no
extractor runs too: `.run(async || Ok(Done::notice("Done")))`.

A context names the panel's type of user, `PageContext<User>` for `Panel::<User>`, which
implements `navis::PanelUser`. A resource never names the panel, so a context, an `allowed` or a
`policy` written for another type of user stops the application at start, naming the action.

## Asking something

An action whose closure takes an input struct last asks for it before running: a form generated
from the struct's fields, like a resource's, with its validation and errors. A field named like
one of the model's columns starts with the record's value. `.form(..)` changes it, after
`.run(..)`, naming the struct's fields with `#[derive(navis::Fields)]` on it, as
`.form(|form| form.field(Restock::amount).label("Boxes"))` above does:

```rust
#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Restock {
    #[validate(min_value(1))]
    pub amount: i64,
}
```

The action's form takes the options of a resource's form about its fields and sections:
labels, help, `.textarea()`, `.money(..)`, `.columns(..)`, `.section(..)`, `.visible_when(..)`,
`.choices_for(..)`, and its tabs, steps and fieldsets (`.tab(..)`, `.step(..)`, `.fieldset(..)`):
a dialog in steps checks each step on "Next" before the action runs.
It names only its own struct's fields, so a misspelled field, a column of the model or a field of
another struct doesn't compile; nor does what only a resource's form has, such as
`.create_in(..)`, `.block(..)`, `.disabled()` or a field's `.suffix_action(..)`.

The form shows in the panel's dialog, or on a page of its own without the script; what breaks
the struct's rules comes back under its fields.

`.description(..)` says what running the action does: under its question, or under its window's
heading when it asks for something without one. An action that runs at once, with neither, shows
it nowhere.

## The selected rows, and all that match

A bulk action runs on the rows the user ticks. Where the list goes on past the page, the bar offers
the rest too: "All 340 matching", every record the list finds with its tab, search and filters, in a
related list those of its record. The closure is the same: it runs once, with all of them in its
`Vec`, in the list's order.

- The page sends no keys. It sends the list's address, and the server finds the records anew, as the
  list's page does: those the user sees, then the policy for each. An address that isn't the list's
  own, or names a filter or a tab the table or this user no longer has, is refused and nothing runs.
- When more records match by then than the user was shown, nothing runs either: the action asks
  again, with the new number.
- An action takes up to 1,000 records at once, ticked or matching. Past that the bar says "At most
  1,000 at a time", and the user narrows the list. `actions.bulk_limit(5_000)` changes it for the
  resource. The records are all read into memory, and a policy that asks the database asks it for
  each, so leave larger sets to a [queued job](#progress-of-queued-work).
- A table [without a count](tables.md#pages) doesn't offer it, as it has no number to show.

A table with [`.export_csv()`](tables.md#export) has "Export" in the bar as well.

## How its window looks, and where it opens

`.window(Window::new())` says how the window of the action's form looks, and `.open_in(..)` where
it opens, both after `.run(..)`:

```rust
Action::new("refund")
    .description("The customer gets the money in three to five days.")
    .run(async |cx: RecordContext<User, Order>, input: Refund| {
        let mut order = cx.into_record();
        order.update().status(OrderStatus::Cancelled).await?;
        Ok(Done::notice(Notice::new("Refunded").body(input.reason)))
    })
    .window(
        Window::new()
            .heading("Refund :title")
            .icon(Icon::Wallet)
            .width(Width::Wide),
    )
    .open_in(Place::Drawer)
```

| Option of `Window` | What it does |
| --- | --- |
| `.heading(text)` | In place of the action's label |
| `.description(text)` | Under the heading |
| `.icon(icon)` | Before the heading, in the action's colour |
| `.width(width)` | `Narrow` (24 rem), `Medium` (32, as without it), `Wide` (48), `Full` (the width of the screen) or an exact `Length`. On a phone one wider than the screen takes all of it |
| `.sticky_footer()` | The form's buttons stay in view while a long form scrolls, see below |

- The texts are translated like any caption and take the question's placeholders: `:title` on a
  row action, `:count` (with the language's count forms, `"One product|:count products"`),
  `:label` and `:plural`. Another one stops the application at start.
- When both the action and its window have a description and the action has no question, the
  window's stands under the heading and the action's above the form.
- `Place::Modal` is the default. `Place::Drawer` opens from the side, over the same page.
  `Place::Page` is a page with an address, so the back button and a reload work; it comes back
  where the action was run. A bulk action on so many records that their keys don't fit in an
  address opens in a dialog instead.
- Without the script each of them is a page, which shows the heading, the description and the
  icon too.
- In a dialog and a drawer the form's buttons always stay at the foot while the form scrolls.
  `.sticky_footer()` keeps them there on a page as well, and a step's "Next" in all of them, and on
  a phone above the keyboard.

An action that asks for nothing opens no window of its own, so `.window(..)` and `.open_in(..)`
don't compile on it: its question stands in the panel's own dialog, with the action's icon and
`.description(..)`. A resource's form and a record's page take the same `Window`: see
[Forms](forms.md#how-its-window-looks).

## Who may run it

An action is allowed where the resource's policy allows changing the record (`update`).
`.policy(OrderPolicy::refund)` names another method of a policy; `.permission(Permission::Delete)`
asks the resource's policy for deleting instead. An action names one of the two, once: a second
doesn't compile. `.allowed(..)` narrows it further, for the user and the record. It takes the
record's context by reference, as a record page's `allowed` does: every `allowed` in the panel
takes the context of where it is asked, `&PageContext<User>` about no record and
`&RecordContext<User, Post>` about one. Given twice, both must allow:

```rust
Action::new("Publish").allowed(|cx: &RecordContext<User, Post>| cx.record().author_id == cx.user().id)
```

`cx.operation()` there says `Delete` for an action allowed as deleting is
(`.permission(Permission::Delete)`) and `Update` for any other.

A user who may not run an action doesn't see its button, and the server refuses it with a 403
when it is sent anyway. Of the selected records, a bulk action runs on those the user may run it
on, and its notice says how many that was and how many were left out, after the action's own words:
"Reminders sent. 328 done. 12 left out: you may not do this with them."

### Shown disabled, with the reason

A plain `false` leaves the button out. Where the user should know why, answer with the framework's
`laravel::auth::Access`, as a policy method may: refused with `Access::deny("..")`, the button
shows disabled and says why.

```rust
Action::new("refund").allowed(|cx: &RecordContext<User, Order>| match cx.record().status {
    OrderStatus::Paid => Access::allow(),
    OrderStatus::Placed => Access::deny("Nothing has been paid yet"),
    _ => false.into(),
})
```

A policy says it the same way, for Edit, Delete, Create and Duplicate too:

```rust
#[policy]
impl OrderPolicy {
    pub fn delete(user: &User, order: &Order) -> Access {
        if order.status == OrderStatus::Paid {
            return Access::deny("Paid orders can't be deleted");
        }
        user.is_admin.into()
    }
}
```

- It holds wherever the action shows: a row and its menu, a record's header, the bar of the
  selected rows, a `RecordList`, a form's field, and a [button](#running-it-from-elsewhere) of a
  page or a notice.
- The reason shows where the button is pointed at, focused or pressed, and under the item's label in
  a menu. The button keeps its place among the keyboard's stops, and a screen reader reads the reason
  with its label. It works without the script.
- It is translated like any caption. It may hold data, `Access::deny(format!("{} holds it", user.name))`,
  and is escaped.
- When both `allowed` and the policy refuse, a plain refusal wins and the button isn't shown: the
  reason is for those who could run the action but for that. `Access::deny_as_not_found()`,
  `Access::deny_with_status(..)` and the framework's own sentence are plain refusals too.
- In the bar of the selected rows an action shows disabled when it runs on none of the page's rows.
  A row no bulk action takes has its box disabled, with the reason.
- The server refuses the action however it is sent, and says the reason: in a notice, or on the page
  of the 403 without the script. A bulk action leaves such records out and its notice says why.

## Running it from elsewhere

`Button::action(..)` is a button that runs a row action on a record, in a notice or on any page
of blocks. The action is named by a constant, typed by its resource, which the resource and the
button both use:

```rust
pub const UNARCHIVE: ActionName<Products> = ActionName::new("unarchive");

fn actions(actions: Actions<Product>) -> Actions<Product> {
    actions
        .row(Action::new("archive").run(async |cx: RecordContext<User, Product>| {
            let mut product = cx.record().clone();
            product.update().status(Status::Archived).await?;
            Ok(Done::notice(
                Notice::new("Archived").actions([Button::action(UNARCHIVE, &product).label("Undo")]),
            ))
        }))
        .row(
            Action::new(UNARCHIVE)
                .label("Put back on sale")
                .allowed(|cx: &RecordContext<User, Product>| cx.record().status == Status::Archived)
                .run(async |cx: RecordContext<User, Product>| {
                    let mut product = cx.into_record();
                    product.update().status(Status::Active).await?;
                    Ok(Done::notice("Back on sale"))
                }),
        )
}
```

- The button says the action's label until `.label(..)` says otherwise, and takes a button's other
  options. In a notice it is small and outlined by default.
- The click goes to the action's own address, where everything is asked again: the resource's
  scope and policy, the action's `allowed`, its question and its form. Then it comes back to the
  page the button was on.
- A button may be older than what it acts on: the record may have changed, or be gone. The action
  then doesn't run and a notice says why. Let `allowed` say when the action still makes sense, as
  `UNARCHIVE` does: without the script a second click sends it a second time.
- The button shows as the action's own does: not where the user may not run the action, and
  disabled, with the reason, where the refusal [gives one](#shown-disabled-with-the-reason). Each
  resource's records are read for it with one query.
- A record of another resource's model doesn't compile. A name the resource doesn't list, or
  lists as a bulk action, stops the page in a debug build; a release build draws no button and
  logs it.

An action named in one place only needs no constant: `Action::new("refund")`.

## Progress of queued work

Work for many records goes to the framework's queue as a batch, a job each, and
`Notice::progress(batch)` shows how far it is. The notice stays, with a bar and "340 / 1,200",
comes back on the user's next pages, and turns into the news of how the batch ended:

```rust
Action::new("send-invoices")
    .label("Email the invoices")
    .run_many(async |orders: Vec<Order>| {
        let invoices = orders.iter().map(|order| SendInvoice { order: order.id });
        let batch = queue::batch(invoices).allow_failures().await?;
        Ok(Done::notice(
            Notice::new("Emailing the invoices")
                .progress(batch)
                .then("The invoices are sent")
                .cancellable(),
        ))
    })
```

It needs two things of the application:

- **The queue's tables.** A batch keeps its counts in `job_batches` and `job_batch_jobs`, on every
  queue connection. The framework's migration makes them, with the jobs' own table: a file such as
  `database/migrations/0001_01_01_000002_create_jobs_table.rs` that holds `laravel::queue::tables!();`.
  Without them `queue::batch(..).await?` fails, so the action does.
- **A worker.** `queue:work` runs the jobs. With none running the bar stays at zero; after 15
  seconds a debug build says "Waiting for a queue worker" in the notice. On the `sync` connection
  every job runs before the action answers, so the notice comes with the news at once.

The numbers are jobs. A job for each order reads as orders; a job for a hundred of them reads as
hundreds.

What it says at the end:

| The batch | The notice |
| --- | --- |
| Every job ran well | `.then(..)`'s text, or the notice's own title with "1,200 done"; closes as good news does |
| Some jobs failed, with `.allow_failures()` | "1,180 done, 20 failed", a warning |
| A job failed, without `.allow_failures()`: the batch stops at its first failure | "Stopped: a job failed" |
| The user stopped it | "Stopped at 340 of 1,200" |
| It had no jobs | "There was nothing to do." |

All but the good news stay until they are closed. The colour, icon, link and buttons given to the
notice are those of the good news; while the batch runs the notice is neutral.

- `.cancellable()` adds a "Stop" button, which asks first. The jobs that haven't started never run;
  what is done stays done, so a job should finish what it began.
- Only the user who got the notice may ask about the batch or stop it. The browser keeps which
  batches they follow, up to five at once, in encrypted cookies of the panel.
- Closing the notice puts it out of sight while the batch runs; the news at the end still comes.
- The page asks every two seconds, every ten after a minute, and not at all while nobody sees its
  tab. Like any refresh, this keeps the user signed in. Without the script each page shows how far
  the batch was when it was opened.
- `.then(..)` and `.cancellable()` come after `.progress(..)`, and `.closes_after(..)` before it,
  for the good news: elsewhere they don't compile.

To show a batch to everyone who may see a page, keep its `BatchId` in a column of your own and put
a [`Progress`](pages.md#how-much-is-done) block on the page.

## A field's action

A form's field can carry an action in its box, `.suffix_action(..)` or `.prefix_action(..)`; it
runs with `run_form` on what the form holds now, and what it returns, `Filled`, may set fields of
the form, which the user then saves or not:

```rust
Action::new("Generate a SKU").run_form(
    async |cx: PageContext<User>, product: Option<Product>, form: Values<Product>| {
        let letters: String = form.text(Product::name).unwrap_or_default().chars().take(3).collect();
        let number = product.map_or(cx.user().id, |product| product.id);
        Ok(Filled::set(
            Product::sku,
            format!("{}-{number:03}", letters.to_uppercase()),
        ))
    },
)
```

See [Forms](forms.md) for where its button goes and how it is allowed.

## Replicate

A built-in row action copies a record. It is off until a resource lists it:

```rust
fn actions(actions: Actions<Post>) -> Actions<Post> {
    actions.row(Action::replicate().except([Post::slug]).on_record())
}
```

- It opens the form for a new record, filled from the record's values in the form's fields; the
  user changes what should differ and saves. Saving is creating a record like any other: the
  store's input struct checks it (a slug that must be unique says so under its field), the
  resource's `store` saves it, with the links of `sync(..)`, in one transaction.
- `.except(..)` leaves columns out of the copy, as the framework's `post.replicate().except(..)`
  does: of one type as an array, of several as a tuple. Their fields start as in a new
  record's form.
- The address of a copy is `url::replicate::<Posts>(&post)`, with the same `.except(..)`: a
  link or `Done::redirect(..)` opens it for any resource that creates records, where the policy
  allows creating one and viewing this one. [The guide to plugins](plugins.md#a-copy-of-a-record) builds Duplicate from
  these parts.
- A file field starts empty: a copy never shares its source's files, which go when either
  record is deleted.
- When the resource's `create` gives the new form values, the record's values win for the
  fields they fill, and `create`'s fill the rest.
- The resource's `create` and `store` may take the original the copy starts from, `Option<Original<Post>>`,
  read again on saving as the form read it; `None` for a form that copies nothing, and
  `Original<Post>` is a 404 there:

```rust
async fn store(
    _cx: PageContext<User>,
    original: Option<Original<Post>>,
    _input: &PostInput,
    create: CreateBuilder<Post>,
) -> navis::Result<Post> {
    match original {
        Some(original) => {
            create
                .set(Post::notes, Some(format!("A copy of {}", original.title)))
                .await
        }
        None => create.await,
    }
}
```

- It is offered where the user may create a record and see this one: the policy's or
  `allowed`'s `Create` and `View`. `.allowed(..)` narrows it, `.label(..)`, `.icon(..)` and
  `.shown(..)` change its button ("Duplicate", with a copy icon), and `.on_record()` offers
  it on the record's page and form too.

## Taking the built-in ones away

Delete, the record's page, the form for a new record and the form for a record are offered by
default, wherever the resource's policy or `allowed` lets the user. `fn actions` takes them
away:

```rust
fn actions(actions: Actions<Tag>) -> Actions<Tag> {
    actions.without_delete().without_create().without_edit()
}
```

`without_view()` takes the record's page away; `without_create()` and `without_edit()` matter
for a resource whose one `input = ..` would give it both forms: its buttons go, and their
addresses answer as for a resource without that form. Who may is still the policy's or
`allowed`'s to say, not these.

## What an action answers

`Done::notice(..)` goes back where the action was run with a notice; `Done::redirect(url)` goes
on to another page, `.and_notice(..)` with a notice there. A field's action answers with
`Filled` (`Filled::set(..)`, `Filled::invalid(..)`), and a `Done` it returns works there too. An action that takes long dispatches a
queued job, as the bulk action above does, and answers at once; for many of them, see
[Progress of queued work](#progress-of-queued-work).

## Before 0.4

`Action::new("Mark shipped")`, a caption as the name, still works: the address is
`mark-shipped` and the button says "Mark shipped". A name of no Latin letters, such as one
written in Ukrainian, is refused where the action is made: name it in Latin letters and put the
words in `.label(..)`.

Actions took the record alone, `.run(async |product: Product| ..)`, named their input with
`.input::<T>()` and were narrowed with `.visible(|product| ..)`. Since 0.5 `.input::<T>()` and
`.visible(..)` are gone: the input struct is the closure's last argument, and `.allowed(..)`
narrows. In 0.4 `.allowed(..)` took the page's context and the record,
`|cx: &PageContext<User>, post: &Post|`; since 0.5 it takes the record's context alone,
`|cx: &RecordContext<User, Post>|`, and reads the record with `cx.record()`. A row action's closure that takes the model itself stops the application at start: a
model is an extractor of its own (the framework binds it from the route, not the record the
action runs on), so take the record through `RecordContext` instead.

---
title: Record pages
order: 4
---

# Record pages

Every record has a page of its own at `{panel}/{resource}/{key}`, read only: its values, then
the cards and related lists its edit page shows. Its header holds **Edit**, the actions offered
on the record (`Action::on_record()`) and **Delete**, as the edit page does. The eye on a
table's rows opens it, a click on a row opens it too, and a related record's title in a table
leads to it; where the user may not read a record, they lead to its form instead.

Opened from the table, the page has two arrows before Edit that lead to the records before and
after it there, in the table's search, filters, sort and pages; ← and → do the same, and E opens
the form. Its "back" link returns to the table as it was left.

The page works without the script: its links, its menus and its related lists' tabs are links
and forms.

## What it shows

Without anything written, the page follows the form: its sections, their columns and the
fields' labels and widths. Each value shows as the table shows the column of the same name, so
money, dates, badges, booleans and related records read the same in both places (a column's
`.description(..)` line stays in the table: here every value has a detail of its own); a field
the table has no column of shows as its kind asks:

- money in the field's currency, dates and times on the panel's clock, to the minute;
- an enum in words, with the colour and icon the table gives the value;
- a belongs-to or a morph-to as the related record's title, leading to its page;
- a many-to-many as chips, each leading to its record, the rest behind "+N";
- Markdown formatted, long text wrapping, lists as chips, rows as a small table, named values as
  pairs, pictures as thumbnails and other files as links.

A password field never shows, an encrypted column shows only that it has a value (see
[Encrypted columns](forms.md#encrypted-columns)), and a field the form shows only while another holds some value
shows only then. A value the record doesn't hold shows a dash, or is left out on request (see
[Empty values](#empty-values)). A resource without a form shows its table's columns.

## Laying it out

`fn view` names the values and their sections, as `fn form` names fields. Naming any replaces
what the page takes from the form.

```rust
fn view(view: RecordView<Order>) -> RecordView<Order> {
    view.open_in(Place::Drawer)
        .detail(Order::number)
        .detail(Order::customer)
        .detail(Order::status)
        .section("Payment")
        .columns(Columns::Two)
        .detail(Order::total_cents)
        .label("Total")
        .detail(Order::placed_at)
        .label("Placed")
}
```

`.detail(..)` takes a column of the model, a belongs-to or a morph-to the resource lists, or a
many-to-many in `sync(..)`; `.label(..)`, `.span(..)` and `.wide()` change the value named last, and
`.section(..)`, `.description(..)` and `.columns(..)` work as in a form. As there, each is
checked when the code compiles: a detail's option follows its detail right away,
`.description(..)` right after `.section(..)`, `.columns(..)` before the first detail (the
page's) or right after `.section(..)` (the section's), and a section with no detail after it
doesn't compile. `.open_in(..)` and `.style(..)` are the page's own settings and go anywhere but
between a detail and its options.

### What a value shows besides itself

After `.detail(..)`, these change that value:

| Method | What it does |
|---|---|
| `.label_position(LabelPosition::Inline)` | the label beside the value; `Hidden` keeps it for screen readers only |
| `.placeholder("Not yet")` | what an empty value shows instead of a dash |
| `.hint("On the invoice")` | a short note at the end of the label's line |
| `.helper("Charged to the card on file.")` | a line of help under the value |
| `.prefix("No.")`, `.suffix("kg")` | text before and after the value |
| `.tooltip(\|order\| ..)` | text where the pointer rests, from the record |
| `.link(\|order\| ..)`, `.new_tab()` | a link worked out from the record |
| `.copyable()` | a button that copies the value |
| `.icon(Icon::Receipt)` | an icon before the value |
| `.color(Color::Success)` | the value in a colour of the panel's palette |
| `.money(Currency::USD)`, `.money_minor(..)`, `.numeric(2)` | money or a number, as a table's column shows it |
| `.date()`, `.date_time()`, `.time()`, `.with_seconds()`, `.since()` | a date, a time, or how long ago |
| `.badge()` | the value as a badge, in the colours the table's column gives it |
| `.image()`, then `.round()`, `.disk("s3")` | a stored picture, as a [table's column](tables.md#pictures-and-colours) shows it, larger |
| `.swatch()` | a colour as a dot beside its value |
| `.kind(..)` | a kind of `navis::kind` or a plugin's ([Writing a plugin: kinds](plugins.md)) |

The value shows as the table's column of it does unless the detail names a kind, which also wins
over how the form's field shows it (a file field's large pictures, Markdown). Like a column's,
these take only a value of their type: `.money(..)` on a detail of text doesn't compile.

A many-to-many's detail shows its records as chips, each leading to its own page, so
`.tooltip(..)`, `.link(..)`, `.new_tab()`, `.copyable()`, `.icon(..)` and the kinds don't compile
after it.

`.label_position(..)` before the first detail puts every label of the page there; a value's own
`.label_position(..)` wins. After `.section(..)`, `.collapsible()` lets the user fold the
section, `.collapsed()` starts it folded, and `.aside()` puts its heading and description
beside its values on a wide window.

`.tab(label)` starts a tab at the value named next, one shown at a time, the values before the
first tab above them; `.fieldset(legend)` boxes the values after it. A page drawn from the form
shows the form's tabs, and its steps as tabs.

```rust
fn view(view: RecordView<Customer>) -> RecordView<Customer> {
    view.detail(Customer::name)
        .detail(Customer::city)
        .placeholder("Not given")
        .section("Contact")
        .aside()
        .detail(Customer::email)
        .copyable()
        .hint("Receipts go here")
        .helper("Checked when the customer signed up.")
}
```

Texts are translated as the panel's other texts are.

### Empty values

A value the record doesn't hold shows its placeholder: a dash, or its own `.placeholder(..)`.
`Empty::Hide` leaves such values out instead, and a section whose values are all empty with
them, so a record with little filled in shows only what it has. The panel says it for every
page:

```rust
Panel::<User>::new().view_empty(Empty::Hide)
```

and a page's `.empty(..)` says it for its resource before the first detail, or for one value
right after its detail:

```rust
view.empty(Empty::Hide)
    .detail(Product::name)
    .detail(Product::released_on)
    .detail(Product::sale_ends_at)
    .empty(Empty::Placeholder)
```

A value given its own `.placeholder(..)` shows it unless its own `.empty(Empty::Hide)` says otherwise.
A value the user may not see still says "Hidden".

### The form, disabled

`.style(ViewStyle::DisabledForm)` shows the page as the record's edit form with every control
disabled, nothing to save and Cancel to leave; `Panel::view_style(..)` does it for every
resource with a form. Values, each as the table shows it, are the default
(`ViewStyle::Details`).

## Where it opens

A page of its own by default. `.open_in(Place::Drawer)` or `Place::Modal` opens it over the
table instead, for this resource; `Panel::view_in(..)` for every resource. A resource whose form
edits in a drawer or a modal, that has no cards or related lists and doesn't say where its page
opens, shows its records in the same kind of window, as wide as its form's, with the values
before the first section lying on the window as the form's fields do. A resource with cards or
related lists opens its records on a page of its own unless it says otherwise. In a dialog the
page shows its values and its header's buttons: the arrows to the records before and after it
when it was opened from the table, which open them in the same dialog, and a button that opens
it on its own page. Its cards and related lists stay on that page, which opens without the
script too. `.window(Window::new().width(Width::Wide).heading("Order :title"))` says how that window
looks, as [a form's](forms.md#how-its-window-looks).

```rust
fn panel_views() -> Panel<User> {
    Panel::<User>::new().view_in(Place::Modal)
}
```

## Who may read it

A resource's policy needs a `view(user, record)` method beside `view_any`, `create`, `update`
and `delete`. Where it says no, the page is a 403, the row has no eye, and the record's title
leads to its form when `update` allows it. A resource without a policy lets everyone who may
enter the panel read its records.

A value some users don't get takes `.allowed(..)`, as a table's
[column](tables.md#columns-some-users-dont-get) does:

```rust
view.detail(Product::name)
    .detail(Product::cost_cents)
    .money_minor(Currency::USD)
    .allowed(|cx: &PageContext<User>| cx.user().is_admin)
```

Who doesn't get the table's column doesn't get the value here either, and a page laid out as the
form leaves out the fields its user doesn't get. A section or a tab with nothing left isn't drawn.

The related lists on the page are offered to whoever may read the record; their buttons that
add records to it, Create and Attach, only to whoever may change it.

`actions.without_view()` takes the page and the eye away: a click on a row opens the form.

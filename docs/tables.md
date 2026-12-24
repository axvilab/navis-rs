---
title: Tables in detail
order: 1
---

# Tables and filters

A resource's table is generated from the model: a column for each column the model shows. `fn
table` chooses the columns, how they look, the filters and the tabs.

```rust
fn table(table: Table<Product>) -> Table<Product> {
    table
        .column(Product::name)
        .searchable()
        .sortable()
        .column(Product::category)
        .badge()
        .column(Product::collections)
        .at_most(2)
        .column(Product::sale_ends_at)
        .label("Sale ends")
        .date()
        .filter(Product::category)
        .filter(Product::collections)
        .chip_values(3)
}
```

## Each option after its item

The methods that follow a column change that column, and those that follow a filter that filter;
the table's settings, such as `.per_page(..)` or `.default_sort(..)`, may come anywhere. The table
knows, as a type, which item its chain is on and what that column holds, so an option that can't
apply doesn't compile:

- after `.filter(..)` or a setting, a column's option has no column to change;
- `.money_minor(..)` takes a column of whole numbers, `.money(..)` and `.numeric(..)` of numbers,
  `.date()` and `.since()` of dates or moments, `.time()` and `.with_seconds()` of values with a
  time of day, `.date_time()` of both, `.limit(..)`, `.wrap()`, `.code(..)` and `.swatch()` of text, and `.image()` of
  stored files' paths;
- `.kind(..)` takes a kind that shows the column's type: these options are short for the
  built-in kinds of `navis::kind`, and a plugin adds its own ([Plugins: kinds](plugins.md#kinds));
- `.editable()` follows a column of the model, not a computed one or a relation's;
- `.sortable()` and `.searchable()` don't follow a computed column, which the database doesn't
  hold, and `.searchable()` doesn't follow a count or a sum either;
- `.show(..)`, `.count()` and the other aggregates follow a relation's column, and `.show(..)`,
  `.sum(..)` and their kin take a column of the model the relation leads to.
- `.debounce(..)` follows a filter with a box to type in, one of text or one `.at_least()`
  counts; `.presence()`, `.records()` and `.at_least()` follow a relation's filter.

```text
error[E0277]: `String` isn't a whole number
   |     .column(Product::name).money_minor(Currency::USD)
   |                            ^^^^^^^^^^^ needs a column or field of whole numbers
```

A type of your own opts in with one line, such as `impl navis::WholeNumber for Cents {}`. What a
type can't say is checked when the application starts: `.searchable()` on a column the search
can't look in, a date or a yes or no (an enum carries no mark of its own), and `.show(..)` on a
has-many, `.count()` on a belongs-to or `.at_least()` on a belongs-to's filter, which look alike
in their types.

A text worked out from the row, `.helper(..)` under the value, `.tooltip(..)`, `.link(..)` and the
table's `.row_link(..)`, may be `None` for a row that has none:

```rust
.column(Order::number)
.searchable()
.tooltip(|order: &Order| {
    (order.status == OrderStatus::Cancelled).then(|| "Cancelled orders aren't shipped".to_owned())
})
```

## A table in a function of its own

Columns that more than one table shows can live in a function. It takes the table in any state
and returns it in the state it ends on, which `#[navis::resource]` writes for a resource's own
`fn table`:

```rust
fn totals<C: Cursor>(table: Table<Order, C>) -> Table<Order, impl Complete> {
    table.column(Order::total_cents).label("Total").money_minor(Currency::USD)
}
```

## Narrow windows

A table wider than its card scrolls sideways inside it, and on a phone each row becomes a card.
`.visible_from(..)` keeps a column for a window at least that wide, so the ones that matter most
fit a tablet:

```rust
.column(Customer::city)
.visible_from(Screen::Laptop)
```

`Screen::Tablet` (768 px and wider), `Laptop` (1024 px), `Desktop` (1280 px) and `Wide`
(1536 px); `Screen::Phone` is every window.

## Widths

A column of text takes a share of the room the table has to spare, and every other column keeps
to its values' width, so a table that fits its card shows its text whole rather than a gap. A
table too wide for its card cuts long text with an ellipsis, at a width set by the window, and
scrolls. A column can say otherwise:

```rust
.column(Customer::name)
.searchable()
.sortable()
.width(Width::Fr(2))
.column(Customer::email)
.max_width(Length::rem(20.0))
```

`Width::Fr(n)` takes n shares of the room to spare (a column of text takes one), `Width::Auto`
a share whatever the column shows, and `Width::Narrow`, `Medium` and `Wide` a fixed 6, 12 and
20 rem. An exact width is a `Length`: `.width(Length::px(160))`, `Length::rem(12.0)`, or
`Length::percent(25)` of the table. `.min_width(..)` and `.max_width(..)` take a named width or
a length in px or rem; past the most, a value ends in an ellipsis. `.wrap()` lets a long value go
on over more lines instead.

## Row actions

A click on a row opens its record. Everything else a row offers is in the "⋯" menu at its end:
view, edit, the resource's row actions, and delete. When a table's rows offer one thing only, it
is a button instead of a menu. A table can ask for buttons, and an action can say where it goes,
whatever the table says:

```rust
.row_actions(RowActions::FirstInline(1))
.row_action_content(ButtonContent::IconAndLabel)
```

```rust
Action::new("Resend the receipt")
    .icon(Icon::Mail)
    .shown(Shown::Menu)
```

`RowActions::Menu` is the default. With `RowActions::Inline` view, edit and every action are
buttons, and with `RowActions::FirstInline(n)` view, edit and the first n actions, in the order the
resource lists them, with the rest in the menu. Delete is
always the last, in the danger colour. An action keeps its place on every row: a row whose
action is hidden leaves its place empty, and the next action doesn't move up, so the buttons
line up down the table. `ButtonContent::Icon`, the default, shows a button's icon
with its label in a tooltip; `ButtonContent::IconAndLabel` shows both, and
`ButtonContent::Label` the label alone. On a phone, where a row is a
card, more than one button folds into the menu. `Panel::row_actions(..)` and
`Panel::row_action_content(..)` set them for every table.

`.on_record()` offers a row action on the record itself too: in the header of its own page
and its view dialog, of its edit page and of its edit dialog, and of the pages you wrote for it,
beside Delete. A bulk action isn't
offered on the record: `.on_record()` and `.shown(..)` don't compile on one. With more than one action there, they
are the items of a "⋯" menu, Delete last. `.shown(Shown::Inline)` makes it a button there
whatever the others do, and `.shown(Shown::Menu)` an item of the menu; on a phone the buttons
fold into the menu as a row's do. Its visibility and policy are asked of that record,
and once run it comes back to the page it was run from; when the record is gone from the user's
sight, as after Delete, to the table.

## Pages

A table shows 25 rows a page, and the user picks 10, 25, 50 or 100. A table can offer sizes of
its own, "All" among them (up to a thousand rows; past them the pages go on), and add links to
the first and the last page:

```rust
.page_sizes([PageSize::Rows(20), PageSize::Rows(50), PageSize::All])
.per_page(PageSize::Rows(20))
.extreme_page_links(true)
```

`.without_pages()` shows every row, up to a thousand, with no size to pick, for a table that
stays small. `.without_count()` saves the count of a very large table: the pages show previous
and next only. `Panel::page_sizes(..)`, `Panel::per_page(..)` and
`Panel::extreme_page_links(..)` set them for every table. A size that holds no rows, or a first
size the table doesn't offer, stops the application at start.

## Export

`.export_csv()` puts a button in the toolbar that downloads the list as it is shown, every page of
it, as a CSV file: its tab, search, filters and sort, and the columns the user shows.

It also puts "Export" in the bar of the ticked rows, for those alone, or for
[all that match](actions.md#the-selected-rows-and-all-that-match). So the rows have boxes even for a
user who may run no bulk action: whoever sees a row may download it. A related list of these records
has no button in its toolbar, but exports its ticked rows the same way.

`.import_csv(..)` brings records from such a file: see [Importing a file](table/import.md).

## A list with nothing in it

A list without records says that there are none yet, with its "New" and "Import" buttons under it for whoever may use them.
Say what comes first in your own words, which are translated like any others:

```rust
.empty_state("No products yet", "Add the first one or import a list.")
```

A search or a filter that finds nothing says so itself, and how to clear it.

## Saved views

`Panel::saved_views()` lets users save a list with its filters, order and columns under a name, and open it again with one
click: see [Saved views](table/saved-views.md).

## Dates and times

Dates and moments show in the language's own format, and moments on the panel's clock. A moment
or a time of day shows to the minute ("Jul 10, 2026, 1:30 PM"); `.with_seconds()` shows the
seconds:

```rust
.column(Order::placed_at)
.label("Placed")
.with_seconds()
```

`.date()` shows only the date of a moment, `.time()` only its time, and `.since()` how long ago
it was ("3 days ago").

## Enums

An enum column shows its values in words, translated, with the icons (`.icon_for(..)`) and
colours (`.color_for(..)`) the column gives them, as a badge with `.badge()`. Each takes a value
of the column's own type, or of the type inside its `Option` (a text column takes a `&str`), so a
misspelt value or one of another enum doesn't compile. The search finds rows by those words too.
Forms and filters of the same column show the same words, icons and colours.

```rust
.column(Order::status)
.badge()
.color_for(OrderStatus::Paid, Color::Success)
.icon_for(OrderStatus::Shipped, Icon::Truck)
```

A badge of a `String` or of a number shows the value exactly as it is. A type of your own that the
database holds as text reads in words, as an enum does.

## A colour from the row

`.color_by(..)` works the badge's colour out from the row, where listing the values with
`.color_for(..)` won't do:

```rust
table
    .column(Visit::method)
    .badge()
    .color_for("GET", Color::Success)
    .color_for("DELETE", Color::Danger)
    .column(Visit::status)
    .badge()
    .color_by(|visit: &Visit| match visit.status {
        500.. => Some(Color::Danger),
        400..500 => Some(Color::Warning),
        _ => None,
    })
```

The closure answers a `Color` or an `Option<Color>`. When both are given, the row's colour wins;
`None` leaves the value's `.color_for(..)`, or grey. In an enum's column without a badge it colours
the value's icon, as `.color_for(..)` does. A select of the same column, in a form or a filter,
knows no row and shows the colours of `.color_for(..)` alone.

## Code in a cell

```rust
table
    .column(SlowQuery::sql)
    .label("Query")
    .code(CodeLanguage::Sql)
    .wrap()
    .column(SlowQuery::path)
    .code(CodeLanguage::Text)
    .limit(60)
```

`.code(..)` shows a column of text in a fixed-width font, in the colours the block
[`Code`](pages.md) has for the language. `CodeLanguage::Text` is the font alone, for a path, a
class name or a command. The value stays on one line and ends in an ellipsis unless `.wrap()` lets
it go on, and `.limit(..)` cuts it; a line break in it shows as a space. A download holds the plain
text.

## Pictures and colours

```rust
table
    .column(Product::photo)
    .image()
    .round()
    .column(Product::name)
    .column(Product::gallery)
    .image()
    .column(Product::color)
    .swatch()
```

`.image()` shows the stored picture a column names: a `String`, or a `Json<Vec<String>>` of
several, which shows the first and "+N". Every picture is a small tile of one size, so rows don't
move while pictures load, and loads only once it is near the window. `.round()` cuts it to a
circle. A screen reader reads the record's title. An empty column, and a file that is gone, show a
quiet tile; `.placeholder("No photo")` shows words for an empty one. On a phone the first column
after the pictures heads the row's card.

- **The disk** is the one the form's file field of the same name keeps its files on, else
  `public`. `.image().disk("s3")` names another.
- **A private disk** works as far as the framework can sign an address: a local disk with a mount
  and a private Laravel Cloud bucket show their pictures through a temporary address that works
  for an hour, for anyone who has it. A disk without a mount has no address, so its pictures stay
  empty tiles. An S3 disk always gives its public address: in a private bucket the browser is
  refused, and the tile stays empty.
- **A web address** in the column, `https://..` or `http://..`, shows as it is. Any other scheme,
  such as `data:` or `javascript:`, is never loaded.
- **Another host**, an S3 bucket's, a CDN's or a web address's, has to be allowed by the panel's
  Content-Security-Policy, as for a picture in Markdown:

```rust
Panel::<User>::new().content_security_policy(Csp::new().img(Source::host("images.example.com")))
```

`.swatch()` shows a colour written as `#rgb` or `#rrggbb` as a dot of it, ringed so that it shows
on any background. The value is there for a screen reader and where the pointer rests, and stands
beside the dot on a touch screen and on the record's page. Any other text shows as text.

A related list, a card, a page's `RecordList` and a belongs-to's `.show(Product::photo).image()`
draw the same cells, and a download holds the path or the colour as text. Neither compiles on a
column that can't hold one, such as a number, and `.round()` and `.disk(..)` follow `.image()`. A
newtype over a path opts in with `impl navis::FilePath for Photo {}`.

## Changing a value in the table

`.editable()` after a column lets users change its value in the cell, without opening the form:

```rust
table
    .column(Product::name)
    .column(Product::stock)
    .editable()
    .column(Product::status)
    .badge()
    .editable()
    .column(Product::is_featured)
    .editable()
    .column(Product::price_cents)
    .money_minor(Currency::USD)
    .editable()
```

A yes or no is a switch. An enum's value is picked in a select; a line of text, a number and an
amount of money are typed in a box. Both open in place of the value on a click, or on Enter at the
pencil beside it. Enter saves, and so does leaving the cell; Escape puts the old value back. The
table then comes again as it is shown, so helpers, totals and the other cells are right, with the
focus where the user was.

**A cell is saved as the record's form would be, sent with that one change.** It goes through the
same input struct with all its rules, the resource's own `update` and the model's hooks, and only
for who may update the record. Hence:

- A rule another field breaks refuses the cell too. A notice names that field and leads to the form.
- Only the cell's column is written, with `updated_at` and what your `update` or a hook sets, so two
  people changing different cells of one record both keep their change. A `#[transform(..)]` or a
  rule that rewrites values leaves the other columns alone.
- A column whose field the form doesn't send for this record or this user is plain text: one the
  user isn't [allowed](#columns-some-users-dont-get), or one hidden by `.visible_when(..)`.
- Your `update` and hooks see the whole input with the other fields as the record was read. A
  field the resource's `edit` gives a start value has that one.
- A field that the change hides in the form (`.visible_when(..)`) keeps its value in the record: the
  form empties it when it is saved, a cell writes nothing but itself.

Related lists and a page's `RecordList` show the same cells. A related list that is `.read_only()` or
`.without_edit()` shows text; so do a card and a record's page.

Without the script the switches still work, and the rest is text, changed in the form.

`.editable()` follows a column of the model only. On a computed column, a relation's, a count, a
picture and an `Encrypted` value it doesn't compile. The rest is checked at start, with a message
that says why:

- the resource has no form for a record, or the form has no such field or doesn't send it
  (`.disabled()`, `.only_on_create()`);
- there is no control for it in a cell: dates, pickers, lists, Markdown, text of several lines and
  files stay in the form;
- what it offers depends on another field (`.options_for(..)`, `.choices_for(..)`), or another
  field's options depend on it: a cell changes one value, and these only fit each other;
- the form asks for something no record gives, such as a required `reason` that is no column.
  Make it an `Option`, or start it from the resource's `edit`.

## What the columns come to

`.footer_sum()`, `.footer_avg()`, `.footer_range()` and `.footer_count()` after a column put a sum, an
average, the smallest and the largest value, or a count under it:

```rust
table
    .column(Order::total_cents)
    .money_minor(Currency::USD)
    .footer_sum()
    .footer_avg()
    .column(Order::placed_at)
    .footer_range()
```

They are over every record the list finds, not over the page: those of the open tab, the search and
the filters, of what the resource's `fn query` gives the user, and in a related list those of its
record. One query reads them all, and the list's count with them.

- A footer shows as its column does: money as money, a date on the panel's clock.
- A sum and an average follow a column of numbers, a range one of numbers or dates, and a count any
  column. Empty values are left out: an average is of the records that have one, and
  `.footer_count()` says how many do. In a column of yes and no it says how many say yes.
- They follow columns of the model itself. A computed column, a relation's and an encrypted one take
  none, and a footer there doesn't compile; under a related record's column, `.show(..)`, it stops the
  application at start.
- A newtype over a number has them with one line, `impl navis::Numerical for Cents {}`.
- A column [some users don't get](#columns-some-users-dont-get) takes its footers with it: for them
  they aren't worked out at all.
- A [`RecordList`](pages.md#records-of-a-resource) on a page has the footers of the columns it shows,
  over all of its records and not the few it draws; `.without_footers()` takes them away, as under
  the last five orders. A card has none, nor does the CSV.

Under a very large table the sums cost what its count does, a read of every record found.

## Groups of rows

`.group_rows_by(..)` lets users gather the rows under headings. Called again it offers one more:

```rust
table
    .group_rows_by(Order::status)
    .group_rows_by(Order::customer)
    .group_rows_by(Order::placed_at)
```

The toolbar then has a menu of them, with "Not grouped" first, which the list opens with. The choice is
in the address, `?group=status`, beside the search, the filters and the sort; a
[remembered list](#lists-that-open-as-they-were-left) keeps it, the CSV has its order.

- The rows are sorted by the group first, then as the user sorts them. Sorting by the column the rows
  are grouped by turns the groups around.
- A heading says what its rows have in common, as the table's column shows it, how many records the
  group holds under the search and the filters set, and what the
  [footers](#what-the-columns-come-to) come to among them: of the whole group, not of its rows on the
  page. One more query reads them, for the groups the page shows. A table `.without_count()` has no
  number there.
- A group that goes on past the page has its heading again on the next one.
- It takes an enum, yes or no, text, a whole number, a date or a moment, or a belongs-to, whose groups
  are its records, each named by its title, in the order of their keys. Another kind of column or
  relation stops the application at start, and an encrypted column or a many-to-many doesn't compile.
  The column needn't be one the table shows.
- Dates are gathered by the day, the latest first, and moments by their day on the panel's clock.
  Groups of days have no count and no footers. Moments keep the order of their time, so the headings
  of the other columns don't sort meanwhile.
- MySQL compares text without its case by default, so there "Rope" and "rope" are one group.
- Who [doesn't get](#columns-some-users-dont-get) the column, a filter by it or its field isn't
  offered the group, and an address that asks for it shows the rows ungrouped. The same goes for a
  belongs-to whose resource they don't see. A related list doesn't group by the record it is under.

A card and a page's `RecordList` have no groups. The address keeps the name `group` for itself: a
filter of a column named so stops the application at start.

## The order of rows

`.reorderable_rows(..)` lets users put the rows in their own order, which a column of whole numbers
keeps:

```rust
table.column(Collection::name).reorderable_rows(Collection::position)
```

The table opens sorted by that column, and each row has a grip to drag it by. From the keyboard, and
without the script, buttons move a row up and down, also past a page's end.

```rust
tx.schema()
    .alter("collections", |table| {
        table.integer("position").nullable();
    })
    .await
```

- Rows move only while the list shows all of them in that order: with no search, filter or tab set, not
  grouped, and not sorted by another column. A filter that [starts set](#filters-that-start-set) has to
  be cleared first.
- Who may move a record is who may `update` it. A policy that denies it with a reason shows the grip
  disabled, with the reason. Who [doesn't get](#columns-some-users-dont-get) the column, the form's field
  or the detail of that name moves nothing.
- The position isn't typed by anybody, so it needs no field in the input struct, and the form's `update`
  handler isn't called. The panel sets it as `record.update()` does: the model's hooks and events run for
  the record moved, and its `updated_at` changes.
- Where its new neighbours leave no room between their positions, as few of the rows beside it as it
  takes move by one. One query does that, without hooks or events, and their `updated_at` stays. So the
  numbers may have gaps; what counts is their order.
- Records outside what `fn query` gives the user keep their places among the others, so two records never
  come to one position.
- Rows without a position come last, as a new record does when nothing sets one. Those, and rows with
  equal positions, get one of their own with the first move. For the same reason the column can't be
  unique in the database.
- Two users who move rows at once wait for each other. Every move reads the whole list, so this is for
  lists people order by hand, not for tables of hundreds of thousands of rows.

A related list of a has-many orders the rows of its record alone, unless it is `.read_only()` or
`.without_edit()`. A many-to-many's, a relation's through others, a card and a page's `RecordList` show the
order and don't change it. The resource's own table has the rows of every parent, in one order.

A `.default_sort(..)` by another column, or tabs `.without_all_tab()`, stop the application at start.

## Filters

`.filter(..)` adds a filter of a column or a relation, drawn by its type: values to tick for an
enum, yes or no, a range of numbers, amounts or dates. Filters are kept in the address, so a
filtered table can be bookmarked and shared.

- An enum filter of more than ten values picks them in a select with search.
- A date range has a calendar that picks both ends.
- A range or a select of several values applies when the user is done with it: on Enter, its
  Apply button, or when the focus leaves its form.
- A filter of text applies once typing pauses, as long as the panel's `.debounce(..)` or the
  filter's own:

```rust
.filter(Order::number)
.debounce(Duration::from_millis(300))
```

Each set filter is a chip in the toolbar that says its value, opens its form and clears it. A
filter set to several values names two of them and counts the rest ("+3"). `.chip_values(..)`
on a table, or on the panel for every table, names more or fewer; `0` only counts them
("Author +5"):

```rust
.chip_values(3)
```

Relations filter too: by their records, by whether a row has any, or by how many it has. See
[Relations](relations.md#filters).

### Filters that start set

A filter can be set when the list opens, for a list that is mostly read one way:

```rust
.filter(Order::status)
.default_value(OrderStatus::Placed)
.default_value(OrderStatus::Paid)
.filter(Order::placed_at)
.default_range(|today| today.saturating_sub(30.days())..=today)
```

It shows as any other set filter does, so the user sees what narrows the list, and its cross takes
it off.

- `.default_value(..)` follows a filter of choices, of yes and no or of text, and takes a value of
  the column. A filter of choices takes it again for each value.
- `.default_range(..)` follows a filter of numbers or dates. It is worked out on each visit from the
  day it is on the panel's clock, and its range has both ends in it, as the filter's boxes do:
  `from..=to`, `from..` or `..=to`. Moments are asked for by their days, so their range is of
  `civil::Date`s. Money kept in cents takes cents, as its column does.
- One after a filter of the other sort, or after a relation's filter, doesn't compile. A value the
  filter can't be set to stops the application at start.
- A newtype over a number has a range once it says so: `impl navis::Ranged for Cents { type End = i64; }`.

The list opens with these filters, and with the first tab of a table `.without_all_tab()`, only where
its address says nothing of the table. An address with a search, a sort, a page, a tab or a filter
is complete by itself, so a link shows everyone the same list. With every filter taken off the
address is `/admin/orders?page=1`, and that list stays as it is after a reload, the back button, an
action or a saved record.

A related list opens with its resource's filters too. A card, a page's `RecordList` and the panel's
search don't: nothing there would say what is left out. A filter
[some users don't get](#columns-some-users-dont-get) doesn't start for them either.

## Tabs

A tab is a condition with a name, over the list: the records people look for most, one click away.

```rust
fn table(table: Table<Order>) -> Table<Order> {
    table
        .tab("Unpaid", Order::status.eq(OrderStatus::Placed))
        .tab(
            "On its way",
            Order::status.eq(OrderStatus::Paid) | Order::status.eq(OrderStatus::Shipped),
        )
        .tab_using("Mine", async |cx: PageContext<User>| {
            Ok(Order::seller_id.eq(cx.user().id))
        })
}
```

"All" comes first by itself, then the tabs in their order. `.tab(..)` takes the condition, as a
query's `.filter(..)` does. `.tab_using(..)` takes a handler, for a condition that needs the user or
the time: its arguments are extractors, such as `PageContext<User>`, and it runs on each visit.

- Each tab says how many records it holds under the search and the filters set, so the number is
  what a click on it shows. All of them take one more query, with a count for each tab; a table
  `.without_count()` shows tabs without numbers and asks nothing for them.
- The open tab is in the address by its name in English, `?tab=on-its-way`, beside the search, the
  filters, the sort and the page, and another tab keeps all but the page. A saved record, an action
  and the back button come back to it, and the CSV has its rows. A name the table doesn't have
  opens the first tab.
- `.without_all_tab()` leaves out "All": the list opens with its first tab.
- The names are translated as the application's other texts are. One needs a Latin letter or a digit,
  for the address, and two tabs of one address stop the application at start, as does a filter of a
  column named `tab`.

A tab is a convenience, not a limit. It never shows a record the resource's `fn query` keeps from
the user, also when its condition says "or"; and whoever sees the list may open every tab. A tab may
name a column [some users don't get](#columns-some-users-dont-get): its records then tell those
users something about the column.

A related list has the same tabs, over its record's own records. A card and a page's `RecordList`
have none. A condition holds no model in its type, so one about another model's column compiles; the
list then fails on its first visit, and the error names the tab.

## Lists that open as they were left

Leaving a list for another page and coming back by the menu starts it again. A list can instead open
as its user left it:

```rust
table.remember(true)
```

`Panel::remember_lists(true)` does it for every list, and a table's own word wins. It is off by
default: a list that opens narrowed surprises whoever didn't expect it.

- The tab, the search, the filters, the group, the sort and the page size are kept, for each resource apart. The
  page isn't: the list opens on its first.
- The list's plain address, such as the menu's link, leads to the address of that state, so the
  address bar says what the list shows. An address that sets anything of the table wins, and is what
  the list was last at from then on.
- It comes before the filters a list [starts with](#filters-that-start-set): one taken off stays off.
  A list left as it opens by itself keeps nothing, so "the last 30 days" moves on with the days.
- What the table no longer has, or the user
  [no longer gets](#columns-some-users-dont-get), is left out of it.
- It is the user's alone and lives in their session until they sign out or it expires. Nothing is
  kept where it is off. A search may hold somebody's name, so it never goes to a cookie: with the
  `cookie` session driver no list is remembered, and the start says so in the log. Set
  `SESSION_DRIVER` to one that keeps sessions on the server, such as `database`.
- A related list isn't remembered: it belongs to its record.

## Columns some users don't get

`.allowed(..)` after a column or a filter says who gets it, from the page's context, as a page's
and a menu item's `allowed` do:

```rust
table
    .column(Product::name)
    .column(Product::cost_cents)
    .money_minor(Currency::USD)
    .sortable()
    .allowed(|cx: &PageContext<User>| cx.user().is_admin)
    .filter(Product::cost_cents)
    .filter(Product::category)
    .allowed(|cx: &PageContext<User>| cx.user().is_admin)
```

For anyone else the table doesn't have the column. It isn't hidden on the page: it isn't sent at
all, and nothing that would tell its values works.

- There is no cell, no heading, no entry in the column manager, no column in the CSV, and no value
  on a record's page.
- The search, the panel's search among them, doesn't look in it, the table doesn't sort by it,
  also not when the address or `.default_sort(..)` asks, and a filter by the same column is gone
  with it.
- Related lists, cards and a page's `RecordList` show the same table, so the same holds there.
- Another resource's column that shows it, `.column(Order::customer).show(Customer::email)`, or
  works it out, `.column(Customer::orders).sum(Order::margin_cents)`, is gone for the same users.

The rule is asked once a request, not for each row, and isn't about a record: hide a value in some
rows with a computed column that answers `None` there. Given twice, both must agree. Who sees the
records at all is the resource's `fn query` and its policy.

A record's title is for everyone, so the panel never makes one of a column with a rule; a `fn title`
of your own, and a `.helper(..)`, a `.tooltip(..)`, a `.link(..)` or a computed column, says what
its closure says, and the panel can't tell what is in it; nor can it in the reason an action is
refused with. Give a computed column a rule of its own: it takes `.allowed(..)` too.

A rule is about the place it is on. The form's field of the same name takes
[its own](forms.md#fields-some-users-dont-get).

## Relations

A belongs-to shows the related record's title or one of its columns; a has-many or many-to-many
its records' titles, or a count, total, largest, smallest or average of them; a morph-to what its
record is and the title. See
[Relations](relations.md#columns).

## Rows from elsewhere

A table can show rows that aren't a resource's records: rows of another database, a file, an API's
answer, or a list the code holds. Three things make one: a row, the data that reads the rows, and a
`DataTable` that puts them on a page.

### The row

A row is a struct that derives `navis::TableRow`. Each field is a column, with a typed handle as a
model's has, `Rate::zone`, and one field, marked `#[table_row(key)]`, tells the rows apart:

```rust
#[derive(Clone, Debug, navis::TableRow)]
pub struct Rate {
    #[table_row(key)]
    pub code: String,
    pub carrier: Carrier,
    pub zone: Zone,
    pub price_cents: i64,
    pub days: i64,
    pub tracked: bool,
}
```

### The data

`TableData` says what a row is, what the table looks like, and how to read a page of rows.
`#[navis::table_data]` builds and checks its table at start, as `#[navis::resource]` does a
resource's. The table is the same `Table` a resource has, with the same columns and options:

```rust
#[derive(Default)]
pub struct SentMail;

#[navis::table_data]
impl TableData for SentMail {
    type Row = Mail;
    type Narrow = ();

    fn table(table: Table<SentMail>) -> Table<SentMail> {
        table
            .column(Mail::to)
            .searchable()
            .column(Mail::subject)
            .column(Mail::sent_at)
            .since()
            .without_count()
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Mail>> {
        let page = MailApi::sent(ask.search(), ask.offset(), ask.limit()).await?;
        Ok(Rows::more(page.mails, page.more))
    }
}

impl CanSearch for SentMail {}
```

`rows` gets a `TableAsk`, what the page asks for, and answers at most `ask.limit()` rows after the
first `ask.offset()`: with how many there are in all, `Rows::counted(rows, total)`, where the table
counts them (`ask.counts()`), else with whether more follow, `Rows::more(rows, more)`. The panel does
what needs no rows: the columns and their looks, the column manager, the filters' forms and chips,
the links of the pages, the address.

The rest the data does, each part once it says it does. A table that asks for a part its data
doesn't say it does doesn't compile, and the error names the line to add:

| The table has | The data says | And reads |
|---|---|---|
| `.searchable()` columns | `impl CanSearch` | `ask.search()`, or `ask.searched()` for the columns and an enum's values whose words hold it |
| `.sortable()` columns, `.default_sort(..)` | `impl CanSort` | `ask.sort()`: the column and which way; empty values last |
| `.filter(..)` | `impl CanFilter` | `ask.filter(Mail::to)` in the column's type, or `ask.filters()` all at once |
| `.tab(label, kept)` | `impl CanTab` | `ask.tab()`: the `Narrow` of the tab open, an enum of yours |
| `.footer_sum()` and the other footers | `impl CanTotal` | `ask.footers()`, answered with `Rows::with_footers(..)` |
| `.group_rows_by(..)` | `impl CanGroup` | `ask.group()` or `ask.group_order()`: a group's rows come together |

A part asked for and never read, such as a sort the data didn't look at, fails the page in a debug
build and goes to the log in a release one. `count` answers how many rows a tab finds, for the
number on each tab but the open one; without it the tabs have no numbers. `ask.request()` is the
page's request, with its user.

### Rows in memory

Rows that fit in memory need none of that work: `AllRows` answers the ask as a resource's list
answers the same address, with the same search, filters, order, footers, groups and pages. A tab's
rows are yours to pick, as only you know what it keeps:

```rust
/// What a tab of the rates keeps.
pub enum Kept {
    Tracked,
}

#[derive(Default)]
pub struct ShippingRates;

#[navis::table_data]
impl TableData for ShippingRates {
    type Row = Rate;
    type Narrow = Kept;

    fn table(table: Table<ShippingRates>) -> Table<ShippingRates> {
        table
            .column(Rate::carrier)
            .badge()
            .searchable()
            .sortable()
            .column(Rate::zone)
            .sortable()
            .column(Rate::price_cents)
            .money_minor(Currency::USD)
            .sortable()
            .footer_range()
            .column(Rate::days)
            .sortable()
            .footer_avg()
            .filter(Rate::carrier)
            .filter(Rate::price_cents)
            .tab("Tracked", Kept::Tracked)
            .group_rows_by(Rate::carrier)
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Rate>> {
        Ok(AllRows::new(in_tab(&ask)).rows(&ask))
    }

    async fn count(&self, ask: TableAsk<'_, Self>) -> navis::Result<Option<u64>> {
        Ok(Some(AllRows::new(in_tab(&ask)).count(&ask)))
    }
}

impl CanSearch for ShippingRates {}
impl CanSort for ShippingRates {}
impl CanFilter for ShippingRates {}
impl CanTab for ShippingRates {}
impl CanTotal for ShippingRates {}
impl CanGroup for ShippingRates {}

/// The rates of the tab open.
fn in_tab(ask: &TableAsk<'_, ShippingRates>) -> Vec<Rate> {
    let tracked_only = matches!(ask.tab(), Some(Kept::Tracked));
    rate_card().into_iter().filter(|rate| rate.tracked || !tracked_only).collect()
}
```

Text is found whatever its case, whole numbers equal to the search, an enum's values by the words
they show in; rows of the same value go by their keys, and with no sort asked by their keys, the
largest first. Two things differ from a resource's list: a group's heading has no count or footers,
and the case of every alphabet is folded, as PostgreSQL's `ILIKE` folds it, where SQLite's `LIKE`
folds only that of Latin letters.

### Rows in DuckDB

The crate [navis-duckdb](https://crates.io/crates/navis-duckdb) reads the rows of a DuckDB query
through [laravel-duckdb](https://crates.io/crates/laravel-duckdb), with one query for each page:

```toml
[dependencies]
navis-duckdb = "0.2"
laravel-duckdb = "0.5"
```

The row derives `FromRow` too, to be read from DuckDB. `rows` and `count` take the query the rows
come from and add to it the search, the filters, the tab, the sort, the footers, the groups and the
page; a tab keeps an `Sql` condition on the query's columns:

```rust
#[derive(Clone, Debug, duck::FromRow, navis::TableRow)]
pub struct Trace {
    #[table_row(key)]
    pub id: String,
    pub path: String,
    pub status: i32,
    pub took_ms: f64,
    pub started_at: Timestamp,
}

#[derive(Default)]
pub struct Traces;

#[navis::table_data]
impl TableData for Traces {
    type Row = Trace;
    type Narrow = Sql;

    fn table(table: Table<Traces>) -> Table<Traces> {
        table
            .column(Trace::path)
            .searchable()
            .column(Trace::status)
            .sortable()
            .column(Trace::took_ms)
            .sortable()
            .footer_avg()
            .column(Trace::started_at)
            .since()
            .sortable()
            .filter(Trace::status)
            .tab("Errors", "status >= 500")
    }

    async fn rows(&self, ask: TableAsk<'_, Self>) -> navis::Result<Rows<Trace>> {
        navis_duckdb::rows(&ask, "SELECT * FROM traces WHERE kind = 'request'").await
    }

    async fn count(&self, ask: TableAsk<'_, Self>) -> navis::Result<Option<u64>> {
        navis_duckdb::count(&ask, "SELECT * FROM traces WHERE kind = 'request'")
            .await
            .map(Some)
    }
}

impl CanSearch for Traces {}
impl CanSort for Traces {}
impl CanFilter for Traces {}
impl CanTab for Traces {}
impl CanTotal for Traces {}
impl CanGroup for Traces {}
```

A query with a value binds it: `Sql::new("SELECT * FROM traces WHERE site_id = ").bind(site.id)`. The
text of an `Sql` is written in the code; every value goes to DuckDB as a bound parameter and every
column name is a field of the row, quoted, so nothing of the address becomes SQL. Text is searched
with `ILIKE`; a table that doesn't count reads one row more to know whether another page follows.
A `Timestamp` field reads a moment, which laravel-duckdb keeps in a `TIMESTAMP` column in UTC; a
range of days keeps each day as the panel's clock counts it.

### Which reads what

| | Written by hand | `AllRows` | navis-duckdb |
|---|---|---|---|
| Search, sort, filters | what you write | all, as a resource's list | all, in the query |
| Footers, groups | what you write | all | all, in the query |
| Tabs | your `Narrow` | your `Narrow`: pick the rows before | an `Sql` condition |
| Numbers on the tabs | your `count` | `AllRows::count` | `navis_duckdb::count` |
| Pages | `ask.offset()` and `ask.limit()` | sliced from the list | `LIMIT` and `OFFSET` |

### On a page

`DataTable::<ShippingRates>::new()` shows the rows on a [page of your own](pages.md), read from
`ShippingRates::default()`:

```rust
#[navis::page(icon = Icon::Truck, label = "Shipping rates")]
async fn shipping_rates(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Shipping rates").add(DataTable::<ShippingRates>::new()))
}
```

The table works as a resource's list: search, filters and their chips, tabs, sorting, pages with or
without a count, page sizes, the column manager, the CSV download of `.export_csv()` at the page's
address and `/export`, and a [remembered state](#lists-that-open-as-they-were-left). Whoever may open
the page sees the rows; a column or a filter with its own `.allowed(..)` shows only to those it lets
in. When reading the rows fails, the table says it couldn't be loaded and the error goes to the log.

It also goes on a page of a resource or of one of its records, such as a site's checks as a tab of
the site, and on a [page with a key](pages.md#pages-with-a-key), such as the spans of one trace.

**One table of rows on a page.** The table's state is the page's address, in the words a resource's
list uses: `search`, `sort`, `page`, `per_page`, `tab`, `group` and the filters by their columns. A
second table would read the same words, so a page has one; a second stops the page in a debug build,
and a release build leaves it out and logs it. The page's other blocks show with it. Anywhere else, such as on a
resource's own screens, on the dashboard, in a live block or in a page's header, a `DataTable` stops
the page in a debug build and is left out in a release one, with a line in the log.

A `TableData` named like a resource stops the start: the address of its column manager and its
cookie would be the resource's.

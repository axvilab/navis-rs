---
title: Plugins
order: 6
---

# Plugins

A plugin is a crate that adds to the panel: resources, pages, menu entries, columns and fields of its
own kinds. An application adds it with one line, and what it isn't given stays out of the panel:

```rust
Panel::<User>::new().plugin(Reviews::new().per_page(50))
```

## Start one

`laravel navis:plugin Reviews` writes a crate in `packages/navis-reviews` and prints the two lines
that add it to your application. The crate has one page to begin with:

```rust
pub struct Reviews;

impl ServiceProvider for Reviews {}

impl<U: PanelUser> Plugin<U> for Reviews {
    const NAME: &'static str = "navis-reviews";

    fn extend(&self, panel: Extension<U>) -> Extension<U> {
        panel.page::<reviews>()
    }
}

#[navis::page(plugin)]
pub async fn reviews<U: PanelUser>(_cx: PageContext<U>) -> navis::Result<Page> {
    Ok(Page::new("Reviews").add(Text::new("Nothing here yet.")))
}
```

`U` is the application's type of user, which the plugin doesn't know: `PanelUser` gives it a name and
an email. A plugin that needs more asks for it, `impl<U: PanelUser + Reviewer> Plugin<U> for Reviews`,
and a panel whose users don't have it doesn't compile.

`#[navis::page(plugin)]` and `#[navis::resource(plugin)]` leave it to `extend` to add the page or the
resource. Without `plugin` each would join every panel the crate is linked into.

A plugin is also the framework's service provider. In `register` it adds its routes, jobs and
commands, and its tables with `app.migrations().add(migrations())`; in `boot` it does what needs the
running application.

## What it adds

| In `extend` | What it adds |
|---|---|
| `.resource::<R>()` | a resource |
| `.page::<P>()` | a page of the panel, or of a record of its resource |
| `.record_page::<P>(Records::every())` | a [tab on the application's records](#pages-and-actions-on-the-applications-records) |
| `.menu([..])` | entries of the menu |
| `.adjust::<R>(..)` | changes to a resource by [the plugin's settings](#settings) |
| `.translations(Language::Uk, ..)` | its words in a language; the application's own win over them |
| `.templates(..)`, `.assets(..)` | its [templates and files](#templates-blocks-and-controls-with-a-template-of-your-own) |

Two resources or pages at one address stop the start, with a message that names the plugin.

## Settings

A plugin's settings are its own methods. A resource's functions have no `self`, so `extend` hands
them what was set with `adjust`:

```rust
pub struct Reviews {
    per_page: u16,
}

impl Reviews {
    pub fn new() -> Self {
        Self { per_page: 25 }
    }

    pub fn per_page(mut self, rows: u16) -> Self {
        self.per_page = rows;
        self
    }
}

impl ServiceProvider for Reviews {}

impl<U: PanelUser> Plugin<U> for Reviews {
    const NAME: &'static str = "navis-reviews";

    fn extend(&self, panel: Extension<U>) -> Extension<U> {
        let rows = PageSize::Rows(self.per_page);
        panel
            .resource::<ReviewList<U>>()
            .adjust::<ReviewList<U>>(|reviews| reviews.table(move |table| table.per_page(rows)))
    }
}
```

The resource is generic over the user too, when its functions take one:

```rust
pub struct ReviewList<U>(PhantomData<fn() -> U>);

#[navis::resource(plugin)]
impl<U: PanelUser> Resource for ReviewList<U> {
    type Model = Review;
    const PLURAL_LABEL: Option<&'static str> = Some("Reviews");

    async fn allowed(cx: &PageContext<U>, operation: Operation<'_, Review>) -> bool {
        match operation {
            Operation::Delete(review) => review.author == cx.user().name(),
            _ => true,
        }
    }
}
```

## The application's last word

The application changes a plugin's resource in the same way, whichever it writes first: its names,
its table, its form, its actions, and who may do what.

```rust
async fn only_admins(cx: &PageContext<User>, operation: Operation<'_, Review>) -> bool {
    cx.user().is_admin && !matches!(operation, Operation::Create)
}

fn panel() -> Panel<User> {
    Panel::<User>::new()
        .plugin(Reviews::new())
        .adjust::<ReviewList<User>>(|reviews| {
            reviews
                .plural_label("What customers say")
                .table(|table| table.column(Review::stars).sortable())
                .allowed(only_admins)
        })
}
```

`.table(..)` and `.form(..)` add to the resource's own columns and fields. A column of another model
doesn't compile, and changing a resource the panel doesn't have stops the start.

## Kinds

A **kind** is how a column of a table, a detail of a record's page and a value
of a related card show a value, what a table's filter asks for, and how a form's field is edited.
A crate of kinds needs no `Plugin`: the application names them where it uses them.

The panel's own kinds work this way. `.money(Currency::USD)` is short for
`.kind(MoneyKind::new(Currency::USD))`, `.date()` for `.kind(DateKind)`, and so on for
`.money_minor(..)`, `.numeric(..)`, `.date_time()`, `.time()`, `.since()`, `.image()`,
`.swatch()` and `.badge()`: they are in `navis::kind`, beside the trait a plugin implements.

## A kind

A kind is a value that implements `ColumnKind<T>` for the types `T` of the columns it can show.
Its `show` gets the value as the database gave it, a `CellValue`, and gives back what the cell
shows: text, a badge, an icon, or a block of the panel's own. The cell keeps everything else the
column says: its link, tooltip, icon before the value, copy button and helper.

```rust
use navis::kind::{CellContent, CellContext, CellValue, ColumnKind};
use navis::{Align, Color, WholeNumber};

/// How many are left: a red badge at none, an amber one at `low` or fewer.
pub struct StockLevel {
    low: f64,
}

impl StockLevel {
    pub fn new(low: u32) -> Self {
        Self { low: f64::from(low) }
    }
}

impl<T: WholeNumber> ColumnKind<T> for StockLevel {
    fn show(&self, value: &CellValue, cx: &CellContext<'_>) -> CellContent {
        let Some(left) = value.as_number() else {
            return CellContent::text(value.plain());
        };
        let text = cx.number(left, 0);
        if left <= 0.0 {
            CellContent::badge(text).color(Color::Danger)
        } else if left <= self.low {
            CellContent::badge(text).color(Color::Warning)
        } else {
            CellContent::text(text)
        }
    }

    fn align(&self) -> Align {
        Align::End
    }
}
```

`T: WholeNumber` is what the kind shows: on a column of whole numbers `.kind(StockLevel::new(5))`
compiles, on a column of text it doesn't, and the error names what is missing. The value traits
of `navis::value` (`Numerical`, `WholeNumber`, `Dated`, `Timed`, `Textual`, `FilePath`) fit most kinds; a
kind for one type names it, `impl ColumnKind<GeoPoint> for Pin`.

`CellContext` writes values as the panel does, in the reader's language: `cx.number(..)`,
`cx.money(..)`, `cx.date(..)`, `cx.date_time(..)`, `cx.time(..)`, `cx.since(..)`, and
`cx.text(..)` for the plugin's words. `align` says where a table's cell puts the value; amounts
read down a column sit at the end. An empty value shows the column's placeholder and never
reaches the kind.

## Its option

An application may write `.kind(StockLevel::new(5))`. A plugin usually adds an option of its
own, as a trait for the table and the record page, with the type's bound on the method, so a
mistake gets the value trait's message:

```rust
use laravel::model::Model;
use navis::record_view::SingleValueCursor;
use navis::table::ColumnCursor;
use navis::{RecordView, Table};

pub trait StockLevelColumns<T> {
    #[must_use]
    fn stock_level(self, low: u32) -> Self
    where
        T: WholeNumber;
}

impl<M: Model, C: ColumnCursor<Value = T>, T> StockLevelColumns<T> for Table<M, C> {
    fn stock_level(self, low: u32) -> Self
    where
        T: WholeNumber,
    {
        self.kind(StockLevel::new(low))
    }
}

impl<M: Model, C: SingleValueCursor<Value = T>, T> StockLevelColumns<T> for RecordView<M, C> {
    fn stock_level(self, low: u32) -> Self
    where
        T: WholeNumber,
    {
        self.kind(StockLevel::new(low))
    }
}
```

The application imports the trait and names the option after a column or a detail:

```rust
fn table(table: Table<Product>) -> Table<Product> {
    table.column(Product::name).column(Product::stock).stock_level(5)
}
```

A record's page shows a value as the table's column of it does, so the column's kind shows on
the page too; a detail's own `.kind(..)` or option wins there.

## Where it shows

One renderer draws a cell in a table's row, on a record's page and on a related card, so a kind
looks the same in all three. A kind is kept once per column, when the panel starts, and shows a
cell with one call: no query and no work per request beyond its own.

## Filter kinds

A filter's kind says what a table's filter asks for: how it reads what it is set to from the
list's address, writes it back, narrows the list, and what its form and chip show. It is a value
that implements `FilterKind<T>` for the types `T` of the columns it can filter. The panel's own
filters are kinds too: `ChoiceFilter` for an enum, `YesNoFilter` for `bool`, `DateRangeFilter`,
`NumberRangeFilter`, `TextFilter`, and `MoneyKind` and `MinorMoneyKind`, which a filter takes
from its column's money.

```rust
use laravel::db::{Condition, Expr};
use navis::WholeNumber;
use navis::kind::{FilterContext, FilterControl, FilterKind};

/// The rows with `low` or fewer left: `?stock=low`.
pub struct LowStock {
    low: i64,
}

impl<T: WholeNumber> FilterKind<T> for LowStock {
    type Chosen = bool;

    fn read(&self, text: &str) -> Option<bool> {
        (text == "low").then_some(true)
    }

    fn write(&self, _: &bool) -> String {
        "low".to_owned()
    }

    fn condition(&self, column: Expr, _: &bool, _: &FilterContext<'_>) -> Option<Condition> {
        Some(column.le(self.low))
    }

    fn control(&self, chosen: Option<&bool>, cx: &FilterContext<'_>) -> FilterControl {
        FilterControl::choices([("low", cx.text("Few left"))]).ticked(chosen.map(|_| "low"))
    }

    fn chip(&self, _: &bool, cx: &FilterContext<'_>) -> String {
        cx.text("Few left")
    }
}
```

- `read` gets the filter's text from the address, `?stock=low`, and says what the filter is set
  to, its `Chosen`; `None` leaves the list unfiltered by it. The two boxes of a range arrive
  joined, `from..to`, so a form without the script works the same. `write` gives the text back:
  a list's address is readable and can be bookmarked.
- `condition` gets the column as the framework's `Expr` and returns the framework's `Condition`,
  as application code writes them. The list adds it to its one query: a filter adds no query
  of its own.
- `control` says which form the panel draws: `FilterControl::choices(..)` with `.ticked(..)`,
  `yes_no(..)`, `range(RangeOf::Number)` or `range(RangeOf::Date)` with `.between(..)`, or
  `text(..)`; `.prefix(..)` and `.suffix(..)` go beside a range's boxes. Values to tick apply at
  once, a range when the user is done with both ends, a text once typing pauses.
- `chip` is what the filter's chip says. A filter of choices shows as many of the ticked as fit
  and counts the rest; the chip's words are then its tooltip.

`FilterContext` writes values as the panel does (`cx.number(..)`, `cx.money(..)`, `cx.date(..)`,
`cx.text(..)`) and has the panel's time zone, whose days a range of dates counts.

An application writes `.filter(Product::stock).kind(LowStock { low: 5 })`; on a column that
doesn't hold whole numbers it doesn't compile. A plugin adds its option as for a column, on a
table after a filter:

```rust
use navis::table::FilterCursor;

pub trait StockLevelFilters<T> {
    #[must_use]
    fn low_stock(self, low: u32) -> Self
    where
        T: WholeNumber;
}

impl<M: Model, C: FilterCursor<Value = T>, T> StockLevelFilters<T> for Table<M, C> {
    fn low_stock(self, low: u32) -> Self
    where
        T: WholeNumber,
    {
        self.kind(LowStock { low: i64::from(low) })
    }
}
```

```rust
fn table(table: Table<Product>) -> Table<Product> {
    table.column(Product::name).filter(Product::stock).low_stock(5)
}
```

A kind is kept once per filter, when the panel starts. What a filter is set to is read once a
request, for the list, its chip and its form.

## Field kinds

A field's kind says how a form edits a field: the control it is edited with, what the control
starts with, and how what was sent is read before the application's input struct reads it. It
is a value that implements `FieldKind<T>` for the types `T` of the fields it can edit. The
panel's own fields are kinds too: `.textarea()` is `.kind(TextareaKind::new(4))`, `.markdown()`
is `.kind(MarkdownKind)`, `.money(..)` and `.money_minor(..)` are `MoneyKind` and
`MinorMoneyKind`, the same values a column and a filter take, and a field of text, a number, a
date, a time or a yes or no takes the kind of its type unless it names one.

```rust
use navis::WholeNumber;
use navis::kind::{Control, FieldContext, FieldKind, Sent};

/// A count typed as people write it, `1,200` or `1 200`, with "pcs" after the box.
pub struct StockCount;

impl<T: WholeNumber> FieldKind<T> for StockCount {
    fn control(&self, cx: &FieldContext<'_>) -> Control {
        Control::text().decimal_keys().suffix(cx.text("pcs"))
    }

    fn read(&self, sent: &str, cx: &FieldContext<'_>) -> Sent {
        // What groups thousands goes; the reader's decimal separator stays, and fails.
        let decimal = cx.decimal_separator();
        let digits: String = sent
            .chars()
            .filter(|c| !c.is_whitespace() && (*c == decimal || !matches!(c, ',' | '.')))
            .collect();
        if digits.is_empty() {
            return Sent::value("");
        }
        match digits.parse::<i64>() {
            Ok(count) => Sent::value(count.to_string()),
            Err(_) => Sent::invalid(cx.text("Not a number of items.")),
        }
    }
}
```

- `control` says which control the panel draws: `Control::text()`, `number()`, `textarea(rows)`,
  `checkbox()`, `select(..)` of values and their labels, `date()`, `time()`, `date_time()`,
  `password()`, or one of the browser's own boxes, `input(InputType::Color)` (also `Email`,
  `Url`, `Tel` and `Range`, a slider). `.prefix(..)` and `.suffix(..)` go inside the box,
  `.step(..)` and `.range(min, max)` set a number's or a slider's steps and ends, and
  `.decimal_keys()` is for amounts typed as people write them. The panel draws the label, the
  helper, the error under the field and what was typed when the form comes back; the control
  works without the script.
- `fill` is what the control starts with, from the record's value, a `CellValue`; the value as
  text unless the kind says, as money shows `19,99` in Ukrainian.
- `read` gets what was sent, as text, and says what the input struct gets: `Sent::value(..)`,
  `Sent::left_out()`, or `Sent::invalid(message)` when it can't be read at all. Then the form
  comes back with the message under the field and what was typed, and nothing is saved. A kind
  never writes, and the rules about what is allowed (required, at most, unique) stay the input
  struct's.

`FieldContext` has the field's name, the reader's language (`cx.text(..)`, `cx.number(..)`,
`cx.decimal_separator()`) and the panel's clock and time zone. A plugin adds its option as for
a column, on a resource's form and on a page's form after a field:

```rust
use laravel::model::Model;
use navis::form::cursor::FieldCursor;
use navis::{Form, InputForm};

pub trait StockCountFields<T> {
    #[must_use]
    fn stock_count(self) -> Self
    where
        T: WholeNumber;
}

impl<M: Model, C: FieldCursor<Value = T>, T, I> StockCountFields<T> for Form<M, C, I> {
    fn stock_count(self) -> Self
    where
        T: WholeNumber,
    {
        self.kind(StockCount)
    }
}

impl<I, C: FieldCursor<Value = T>, T, R> StockCountFields<T> for InputForm<I, C, R> {
    fn stock_count(self) -> Self
    where
        T: WholeNumber,
    {
        self.kind(StockCount)
    }
}
```

```rust
fn form(form: Form<Product>) -> Form<Product> {
    form.field(Product::stock).stock_count()
}
```

On a field that doesn't hold whole numbers it doesn't compile. Files, lists and fields that pick
related records are drawn in the panel's own way and take no kind. A kind is kept once per
field, when the panel starts.

## Templates: blocks and controls with a template of your own

What the panel's blocks don't draw, a plugin draws with a template, a stylesheet and a script of
its own. It gives them to the panel in `extend`, under its `NAME`:

```rust
impl<U: PanelUser> Plugin<U> for ActivityLog<U> {
    const NAME: &'static str = "navis-activity";

    fn extend(&self, panel: Extension<U>) -> Extension<U> {
        panel
            .templates(laravel::embed!("resources/views"))
            .assets(laravel::embed!("public"))
            .translations(Language::Uk, include_str!("../lang/uk.json"))
    }
}
```

`NAME` is the crate's name: letters, digits and dashes, anything else doesn't compile. Two plugins
of one name stop the start.

`block::Template` is a block drawn by a template, with the files it needs. Wrap it in a type, so that
an application writes Rust and never sees the template:

```rust
use laravel::view::data;
use navis::block::{Block, Template};

#[derive(serde::Serialize)]
pub struct Change {
    pub what: String,
    pub by: String,
}

pub struct Timeline(Template);

impl Timeline {
    pub fn new(changes: Vec<Change>) -> Self {
        Self(
            Template::new("navis-activity::timeline", data! { changes })
                .stylesheet("navis-activity", "timeline.css")
                .script("navis-activity", "timeline.js"),
        )
    }
}

impl From<Timeline> for Block {
    fn from(timeline: Timeline) -> Self {
        timeline.0.into()
    }
}
```

It goes wherever a block does: `Page::new("Log").add(Timeline::new(changes))`.

```html
{%- if changes %}
<div class="activity-timeline" data-activity-timeline>
  <ol>
    {%- for change in changes %}
    <li><strong>{{ change.what }}</strong> {{ change.by }}</li>
    {%- endfor %}
  </ol>
  <button type="button" hidden>{{ __("Show earlier") }}</button>
</div>
{%- else %}
<p>{{ __("Nothing has happened yet") }}</p>
{%- endif %}
```

- The template writes values escaped, and its words with `__()`: the plugin's translations, or the
  application's, which win.
- The files load where the block shows and nowhere else. A script loads once, however many blocks
  need it.
- The panel's Content-Security-Policy stays as it is: a script or a `<style>` written in the
  template doesn't run. Colors, spaces and corners are the panel's variables, `var(--nv-muted)`,
  `var(--nv-line)`, `var(--nv-space-4)`, so the block follows the theme and the density.
- Let the template show everything, and the script only improve it: above, the button is hidden
  until the script has folded something.
- An application changes the look with a template of its own,
  `resources/views/vendor/navis-activity/timeline.html`.

A page's parts come and go without a full load, so a script sets up what is on the page when it
loads, then whatever `navis:ready` brings, in `detail.root`:

```js
(function () {
  function setUp(root) {
    root.querySelectorAll("[data-activity-timeline]").forEach(function (timeline) {
      if (timeline.dataset.ready) return;
      timeline.dataset.ready = "true";
      // ..
    });
  }

  setUp(document);
  document.addEventListener("navis:ready", function (event) { setUp(event.detail.root); });
})();
```

The same element may come twice, which is what `data-ready` is for.

A field's kind is edited with a template the same way, `Control::template(..)`:

```rust
impl<T: Textual> FieldKind<T> for Counted {
    fn control(&self, _: &FieldContext<'_>) -> Control {
        let most = self.most;
        Control::template(
            Template::new("navis-activity::counted", data! { most }).script("navis-activity", "counted.js"),
        )
    }
}
```

Its template also has `field`: the `name` and `id` the control must carry, the `value` to start
with, its `label`, and whether it is `required` and `invalid`. The panel draws the label, the
helper and the error around it, and reads what was sent under `name`:

```html
<input type="text" name="{{ field.name }}" id="{{ field.id }}" value="{{ field.value }}" maxlength="{{ most }}"
  {%- if field.required %} required{% endif %}
  {%- if field.invalid %} aria-invalid="true" aria-describedby="{{ field.id }}-error"{% endif %}>
```

In a table's cell and in a form's rows the field is a plain box of text. A missing template or data
that isn't a struct or a map fails the page and says which template; a missing file does so in a debug
build, and in a release build is logged and left out.

A plugin is code the application trusts: its templates and scripts run as the panel's own.

## Pages and actions on the application's records

A history, notes or files belong to records the plugin knows nothing of. A page that takes an
`AnyRecord` is for the records of any resource:

```rust
#[navis::page(label = "History")]
async fn history<U: PanelUser>(_cx: PageContext<U>, record: AnyRecord) -> navis::Result<Page> {
    let changes = Activity::query()
        .filter(Activity::subject_type.eq(record.morph_name()))
        .filter(Activity::subject_id.eq(record.key().parse::<i64>().ok()))
        .latest(Activity::id)
        .get()
        .await?;
    let mut page = Page::new(format!("History of {}", record.title()));
    for change in changes {
        page = page.add(Text::new(change.what));
    }
    Ok(page)
}
```

`AnyRecord` knows what the panel does: the address of its `resource()`, its `key()` as text, its
`title()`, and the `morph_name()` a polymorphic relation's type column holds. `downcast::<Order>()`
gives the record itself when it is an order. The form and the live blocks of such a page take it in
their handlers too.

The plugin adds the page with `.record_page`, and the application says to which resources:

```rust
pub struct History<U> {
    on: Records,
    user: PhantomData<fn() -> U>,
}

impl<U: PanelUser> History<U> {
    pub fn on(records: Records) -> Self {
        Self {
            on: records,
            user: PhantomData,
        }
    }
}

impl<U: PanelUser> ServiceProvider for History<U> {}

impl<U: PanelUser> Plugin<U> for History<U> {
    const NAME: &'static str = "navis-history";

    fn extend(&self, panel: Extension<U>) -> Extension<U> {
        panel.record_page::<history>(self.on.clone())
    }
}
```

```rust
Panel::<User>::new().plugin(History::on(Records::of::<Orders>().and::<Products>()))
```

`Records::every()` is every resource of the panel, the plugins' own too. The page is a tab beside
the record's own, at `/orders/7/history`. It opens for who may see the record: the resource's
`fn query` and the policy's `view` are asked first, then the page's own
`allowed = fn(&PageContext<U>, &AnyRecord) -> bool`. The start stops when the panel doesn't have a
resource that is named, or the resource has a page at this address already.

`adjust` adds an action to a resource the plugin or the application names, after those the
resource has:

```rust
Panel::<User>::new().adjust::<Orders>(|orders| {
    orders.actions(|actions| {
        actions
            .row(Action::new("Print").on_record().run(print))
            .without_delete()
    })
})
```

## A copy of a record

The built-in Duplicate, `Action::replicate()`, is made of public parts a plugin or an
application uses on its own: the address of a copy, `url::replicate::<R>(&record)`, which opens
the form for a new record of `R` filled from the record, `.except(..)` to leave columns out of
it, and `Permission::Replicate`, which allows an action where the policy allows creating a record
and viewing this one. A row action's `.link(..)` leads to an address of its record:

```rust
fn actions(actions: Actions<Product>) -> Actions<Product> {
    actions.row(
        Action::new("copy")
            .label("Duplicate")
            .icon(Icon::Copy)
            .permission(Permission::Replicate)
            .link(|product: &Product| url::replicate::<CopiedProducts>(product).except([Product::name])),
    )
}
```

The address works anywhere a link does, `Button::link(..)` on a page or `Done::redirect(..)`,
for any resource that creates records: the form asks the policy again, and saving it is creating
a record like any other, through the store's input struct.

A whole example plugin, `navis-stock-level`, is in the repository's `examples/` folder, with a
column kind, a filter kind and a field kind; the demo uses all three on its products.
`examples/activity`, `navis-activity`, is a plugin with a resource, pages, a block and a control of
its own.

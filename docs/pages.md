# Pages of your own

A page of your own is an `async fn` that returns a [`Page`] built of blocks. There is no
template and no HTML: the panel wraps it in its layout, menu, breadcrumbs, theme and
Content-Security-Policy, and it works without JavaScript.

```rust
use navis::block::{Button, Grid, Section, Stat, Text, Trend};
use navis::{Color, Columns, Currency, Icon, Look, MenuGroup, Page, PageContext, Space};

pub const SALES: MenuGroup = MenuGroup::new("Sales").icon(Icon::Wallet).sort(1);

#[navis::page(icon = Icon::ChartColumn, group = SALES, allowed = admins)]
pub async fn reports(cx: PageContext<User>) -> navis::Result<Page> {
    let orders = Order::query().count().await?;
    Ok(Page::new("Reports")
        .description("How the shop is doing")
        .actions([Button::link("All orders", navis::url::list::<Orders>()).look(Look::Outline)])
        .add(
            Grid::new(Columns::Three)
                .gap(Space::Large)
                .add(
                    Stat::new("Orders", orders)
                        .trend(Trend::up("12%"))
                        .color(Color::Success),
                )
                .add(Stat::new("Paid", cx.money(2061.5, Currency::USD))),
        )
        .add(Section::new("Low stock").add(Text::new("Braided dock line — 0"))))
}

fn admins(cx: &PageContext<User>) -> bool {
    cx.user().is_admin
}
```

## The attribute

| Setting | What it does | Default |
|---|---|---|
| `slug = "reports"` | the page's address, `/admin/reports`: lower-case letters, digits, `-` and `_`, beginning and ending with a letter or a digit. One of the panel's own addresses (`login`, `columns`, `pick`, `related` and the like) doesn't compile | the function's name, `sales_report` → `sales-report` |
| `label = "Reports"` | its name in the menu, translated | the function's name, `Sales report` |
| `icon = Icon::ChartColumn` | its icon in the menu | a page |
| `group = SALES` | the menu group it is in, a `MenuGroup` constant ([below](#the-menu)), after that group's resources | no group |
| `sort = 2` | its place in its group, lowest first | `0` |
| `under = Orders` | the resource, or the page, whose entry it stands under in the menu ([below](#entries-under-others)) | none |
| `allowed = admins` | `fn(cx: &PageContext<User>) -> bool`, on a record's page `fn(cx: &RecordContext<User, Order>) -> bool`: who sees it in the menu and may open it; anyone else gets a 403. Every `allowed` takes the context of where it is asked, by reference: an action's takes the record's, a resource's the page's and the operation | everyone who enters the panel |
| `badge = waiting` | `async fn(PageContext<User>) -> navis::Result<Option<Badge>>`: a badge beside it in the menu | none |

`#[navis::page(dashboard)]` is the page at the panel's own address ([below](#the-dashboard)).

The panel stops at start when a page shares its address with a resource or another page, or
when its `PageContext` is of another type of user than the panel's.

A resource puts a badge beside itself the same way, with `async fn badge(cx: PageContext<User>)
-> navis::Result<Option<Badge>>` in its `impl Resource`, the same context as a page's badge. A
badge is the `Badge` block: `Badge::new("5").color(Color::Warning).tooltip("New orders")`, with an
icon or a dot if you like. It is worked out on every page that shows the menu, so keep it to one
quick query, or cache it.

## The menu

A group of the menu is a constant, defined once with its heading, its icon and its place among
the groups, as `SALES` above. The pages in it name it, `group = SALES`, and so do the resources,
`const GROUP: Option<MenuGroup> = Some(SALES);`, so a misspelt group doesn't compile.

| `MenuGroup` | What it does | Default |
|---|---|---|
| `MenuGroup::new("Sales")` | the group's heading, translated | — |
| `.icon(Icon::Wallet)` | an icon beside the heading | none |
| `.sort(1)` | its place among the groups, lowest first; groups of one `sort` keep the order they first appear in | `0` |
| `.collapsible()` | a click on the heading folds the group, and the browser remembers it as the user left it | always open |
| `.collapsed()` | it starts folded; makes it collapsible | open |

The group of the open page is open whatever was remembered. A folded group shows a dot when an
entry inside has a badge. In the top bar every group is a drop-down already.

The dashboard comes first, then the entries without a group, then the groups. In a group the
entries stand by their `sort`: `sort = 2` on a page, `const SORT: i32 = 2;` on a resource,
`.sort(2)` on a link of your own. Those of one `sort` stand as resources, pages and then links.
The panel stops at start when two groups share a heading but differ in their icon, `sort` or
folding, naming who uses each: define the group once and name that constant.

### Entries under others

An entry may stand under another one's, named by its type:

```rust
impl Resource for Refunds {
    type Model = Refund;
    const UNDER: Option<MenuParent> = Some(MenuParent::resource::<Orders>());
}

#[navis::page(under = Orders)]
async fn returns(cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new(cx.text("Returns")))
}
```

`MenuParent::page::<reports>()` names a page; `under` on a page takes either. The entries under
another show while it, or one of them, is open; until then the parent shows a dot when one of
them has a badge. In the top bar they are always in the drop-down, under their parent. A user who
may not see the parent finds them in their own group, or in the parent's when they name none.

The menu is one level deep: standing under an entry that is itself under another doesn't compile,
nor does standing under a resource with `IN_MENU = false` or under a resource's own page.

### Links of your own

`Panel::menu(..)` puts links beside the resources and the pages, `Panel::user_menu(..)` in the
user menu, above "Sign out":

```rust
Panel::<User>::new()
    .menu([
        MenuItem::link("Shop", "https://shop.example.com")
            .icon(Icon::Store)
            .new_tab(),
        MenuItem::link("Queue", "/horizon")
            .group(SYSTEM)
            .sort(9)
            .allowed(|cx: &PageContext<User>| cx.user().is_admin)
            .badge_using(async |cx: PageContext<User>| failed_jobs(&cx).await),
    ])
    .user_menu([MenuItem::link("Help", navis::url::page::<help>()).icon(Icon::CircleQuestionMark)])
```

| `MenuItem` | What it does | Default |
|---|---|---|
| `MenuItem::link("Queue", "/horizon")` | its label, translated, and where it leads: a text, or an address from `navis::url`. An address such as `javascript:` stops the panel at start | — |
| `.icon(Icon::Store)` | its icon | a link in the menu, none in the user menu |
| `.new_tab()` | opens in a new tab, with a small arrow that says so | the same tab |
| `.allowed(..)` | who gets it. It hides the link only: what it leads to keeps its own checks | everyone who enters the panel |
| `.group(SYSTEM)` | the menu group it is in | no group |
| `.sort(9)` | its place in its group | `0` |
| `.badge_using(..)` | a badge beside it: `async \|cx: PageContext<User>\|` returning `navis::Result<Option<Badge>>`, worked out on every page that shows the menu, for who gets the link | none |

An entry of the user menu stands in the order written and takes no `group`, `sort` or
`badge_using`: one that has them doesn't compile there.

## The context

`cx.user()` is the signed-in user, `cx.lang()` their language, `cx.query("month")` a value of
the page's address, `cx.text("Paid in full")` a text in their language from your translations
(for free text and values; captions are translated for you, see [Translations](#translations)),
`cx.money(2061.5, Currency::USD)` and `cx.number(12480.0, 0)` amounts as their language writes
them. `cx.date(..)` writes a date, or the day of a moment such as `order.placed_at` on the
panel's time zone's clock, and `cx.date_time(..)` a moment to the minute, as a table's date
columns show them. A condition is plain Rust: `if cx.user().is_admin { page = page.add(..) }`.

## Anything a handler takes

A page is a handler as the framework's routes are: beside its context it takes any extractor,
such as `Inject<..>` for a service, `Authenticated<User>`, `Section<..>` for a part of the
configuration or `Session`, in any order. A form's handler does too, its input last.

```rust
#[navis::page(slug = "mailing")]
async fn mailing(_cx: PageContext<User>, mailer: Inject<Mailer>) -> navis::Result<Page> {
    Ok(Page::new("Mailing").add(Stat::new("Waiting", mailer.waiting())))
}
```

A page takes exactly one context, a `PageContext` or a `RecordContext`; it says whose user the
page is for. An argument that isn't an extractor doesn't compile, and neither does a
`RecordContext` of another model than its resource's. A form's handler on a record's page may take
the page's `RecordContext` too. The contexts are the panel's: a route of the application's own
can't take one.

## The page

`Page::new(title)`, `.description(..)` under the title, `.actions([..])` at the end of its
header, `.add(block)` one under another, `.width(Width::Medium)` for its content's width.

## Blocks

Layout: `Section`, `Grid`, `Row`, `Card`. Content: `Heading`, `Text`, `Button`, `Badge`,
`Callout`, `EmptyState`, `Stat`, `Chart` ([below](#charts)), `Progress` ([below](#how-much-is-done)), `Waterfall`, `Code`, `JsonView` and `HtmlPreview` ([below](#time-code-and-data)), `RecordList` ([below](#records-of-a-resource)), `DataTable`, a table of rows that aren't records ([Rows from elsewhere](tables.md#rows-from-elsewhere)), `Shortcuts` ([below](#the-dashboard)), and `Detail`, a name and its value as a record's page shows
them: `Detail::new("Status", Badge::new("Paid").color(Color::Success)).hint("..")`, with
`.label_position(..)`, `.helper(..)`, `.copyable()`, `.link(..)` and `.placeholder(..)`.
Text is a block where a block is taken: `Detail::new("Email", "olena@example.com")`. `Steps`
is a route of steps, the ones reached marked and an icon on its way to the next:
`Steps::new().step("Paid", "Feb 2").step("Delivered", "").reached(1).moving(Icon::Ship)`, with
`.color(..)` and `.vertical()`, and `.add(Step::new("Cancelled").color(Color::Danger))` for a
step with an icon, a colour or a link of its own; a phone shows the steps one under another. Each has its own
options, and every block takes the same settings:

| Setting | Takes |
|---|---|
| `padding`, `padding_x`, `padding_y`, `padding_top`, `padding_bottom`, `padding_start`, `padding_end` | a `Space`: `None`, `ExtraSmall`, `Small`, `Medium`, `Large`, `ExtraLarge`, or `Space::exact(Length::px(20))` |
| `margin` and the same sides | a `Space` |
| `width` | a `Width`: `Narrow`, `Medium`, `Wide`, `Full`, or a `Length` |
| `height` | a `Height`: `Small`, `Medium`, `Large`, or a `Length` |
| `span` | how many columns of its grid: `Columns::Two`, or `Span::Full` for the whole row |
| `align` | `Align::Start`, `Center`, `End` |
| `visible_from`, `hidden_on` | a `Screen`: `Phone`, `Tablet`, `Laptop`, `Desktop`, `Wide` |
| `class` | a class of your own stylesheet, for what the settings don't cover |

Spaces follow the panel's spacing scale and the user's density; a grid stacks on a phone. The
text of a block is always escaped.

An option that switches something on is a method without an argument: `.compact()`,
`.new_tab()`, `.disabled()`; what a block has by default goes with `without_*()`, as a row's
`.without_wrap()`. An option that depends on data goes through `.when(condition, ..)`, and one
that needs a value that may be missing through `.when_some(value, ..)`. Every block takes them,
and so do a page, a table, a form, a record's page, an action and the panel:

```rust
fn ship(order: &Order, tracking: Option<String>) -> Button {
    Button::link("Ship", navis::url::record_page::<packing>(order))
        .when(order.status != OrderStatus::Paid, Button::disabled)
        .when_some(tracking, |button, number| button.tooltip(number))
}
```

## Charts

A chart draws your rows: a line or bars for how a number goes or compares, a donut for the parts
of a whole. Each row gives its name, and each series a number of it:

```rust
fn sales(months: Vec<Month>) -> Chart<Month, Bars> {
    Chart::bar("Sales", months, |month| month.name.clone())
        .series("Paid", |month| month.paid)
        .color(Color::Success)
        .series("Refunded", |month| month.refunded)
        .color(Color::Danger)
        .stacked()
        .money(Currency::USD)
}
```

| | What it does |
|---|---|
| `Chart::line(heading, rows, \|row\| label)` | a line for each series |
| `Chart::bar(..)` | bars, side by side; `.stacked()` puts those of a row on each other |
| `Chart::donut(..)` | a slice for each row, of its one series |
| `.series(label, \|row\| number)` | what it draws of each row: any number, or an `Option` of one; a line breaks where it is `None` |
| `.color(Color::Success)` | the colour of the series named last, when it means something; the others take the panel's palette in order |
| `.money(Currency::USD)` | the numbers are money, in whole units: `\|month\| month.paid_cents as f64 / 100.0` |
| `.numeric(2)` | exactly this many decimals; without it up to two |

A chart without a series doesn't compile on a page, and neither does `.stacked()` on a line or a
second series on a donut. A function that gives one back names its rows and its kind, `Lines`,
`Bars` or `Slices` of `navis::block::chart`, as above, or returns a `Block`.

It takes the settings of every block, `.height(Height::Large)` among them, stands in its own card,
and has none in a `Section` or a `Card`. The numbers on it are written in the reader's language; a
row's label is yours: `cx.date(day)` writes a date. Under every chart the same numbers are a
table, "Show as a table", for screen readers, for copying, and for a browser without JavaScript. A
chart of no rows says "No data yet".

The palette has eight colours, told apart by colour-blind readers in the light theme and the dark
one; with more series than that a table reads better. Your stylesheet may change them:
`--nv-chart-1` to `--nv-chart-8`, and `--nv-chart-success` and the like for `.color(..)`. A chart
in a block that HTMX brings again moves to its new numbers. The library, Chart.js, comes from the
panel itself, and only a page with a chart loads it.

## How much is done

`Progress::new(label, done, total)` is a label, "61 / 93" and a bar. `Progress::of(label, &batch)`
shows a batch of the framework's queue, the jobs that failed in red after those that are done; a
batch that was cancelled says "Stopped" instead. In a [`Live`](#blocks-that-load-later-or-refresh)
block it moves by itself:

```rust
#[navis::page(resource = Orders, slug = "invoices", label = "Invoices")]
async fn invoices(cx: RecordContext<User, Order>) -> navis::Result<Page> {
    Ok(Page::new(format!("Invoices of {}", cx.record().number))
        .add(Progress::new("Paid", 61, 93))
        .add(Live::new(sending).refresh(Duration::from_secs(5))))
}

async fn sending(invoices: Inject<Invoices>) -> navis::Result<Block> {
    let batch = match invoices.batch() {
        Some(id) => queue::find_batch(id).await?,
        None => None,
    };
    Ok(match batch {
        Some(batch) => Progress::of("Sent", &batch).into(),
        None => Text::new("Not sent yet").into(),
    })
}
```

The batch is gone after `queue:prune-batches`, so `find_batch` may give `None` later. A notice that
follows a batch for the user who began it is in
[Actions](actions.md#progress-of-queued-work).

## Time, code and data

Four blocks show what a job did, the way a developer reads it: when each step ran, the code it ran,
what it was given and what it sent.

```rust
#[navis::page(label = "Import log")]
async fn import_log(_cx: PageContext<User>) -> navis::Result<Page> {
    let import = Import::latest().await?;
    let ms = Duration::from_millis;
    Ok(Page::new("Import log")
        .add(
            Waterfall::new(ms(1840))
                .bar(Bar::new("Download the feed", ms(0), ms(310)))
                .bar(
                    Bar::new("Insert an order", ms(310), ms(1360))
                        .depth(1)
                        .badge(Badge::new("×48"))
                        .note("INSERT INTO orders …"),
                )
                .bar(Bar::new("Send the emails", ms(1670), ms(170)).color(Color::Warning)),
        )
        .add(Code::new(import.query).language(CodeLanguage::Sql).copyable())
        .add(JsonView::new(&import.payload).folded_from(2))
        .add(HtmlPreview::new(import.email).height(Height::Large)))
}
```

| | What it does |
|---|---|
| `Waterfall::new(total)` | bars on a line of time `total` long, one under another, with marks of the time under them |
| `.bar(Bar::new(label, start, took))` | a bar that began `start` after the line's start and took `took`, both a `Duration` |
| `Bar` `.depth(1)` | a step of the bar above it: its name moves in |
| `Bar` `.color(..)`, `.link(..)`, `.badge(..)`, `.note(..)` | its colour, where a click on its name leads, a badge beside its name (`×48` for a row that stands for many) and a line under it |
| `Bar` `.selected()` | the bar picked, such as the one whose details the page shows below: its row stands out, and a screen reader hears it as the current one |
| `Code::new(code)` | code in a box of its own, in a fixed-width font; a long line scrolls inside the box |
| `.language(CodeLanguage::Sql)` | its colours and the name on its box: `Sql`, `Json`, `Php`, `Rust`, `Go`, `Shell`, or `Text`, the default, in none |
| `.copyable()` | a button on the box that copies the code |
| `JsonView::new(&value)` | anything serde writes, as a tree of JSON whose objects and lists fold |
| `.folded_from(2)` | the levels from this depth on start folded; `0` folds the whole value. Everything is open by default |
| `HtmlPreview::new(html)` | HTML from anywhere, such as an email, drawn as a browser draws it in a frame of its own, 24rem high unless `.height(..)` says otherwise |
| `.load_images()` | pictures from other sites over HTTPS load too |

Each row of a waterfall says how long it took and when it began in words, so it reads without the
bars, to a screen reader and in a browser without JavaScript. The bars stand where the panel worked
out, in CSS; a phone puts each bar under its words. A bar's name and note are captions, translated as
a step's are.

The colours of code are worked out by the panel as it draws the page, with no script: the language's
words, strings, numbers, comments and the keys of JSON. JSON's tree folds on the browser's own
`<details>`, so it folds without JavaScript too.

The HTML of a preview runs no script, sends no form and can't reach the panel's page, its cookies or
its storage: the frame is sandboxed with an origin of its own, and the document in it brings a
Content-Security-Policy of its own that lets in only its styles and `data:` pictures. Pictures from
other sites stay out, as they tell the site that the email was opened; `.load_images()` lets them in,
and the panel's own policy must allow them too, with `Csp::new().img(Source::Https)` in
`Panel::content_security_policy`. A link in it opens in a new tab and sends no referrer.

## Records of a resource

`RecordList::<Orders>::new()` is a resource's records among a page's blocks, drawn by the resource's
own table: its columns and how they look, a click on the row, the links to a record's page and form,
and the row actions. It may also stand in a [`Live`](#blocks-that-load-later-or-refresh) block:

```rust
async fn unpaid() -> navis::Result<Section> {
    Ok(Section::new("Unpaid orders")
        .actions([Button::link("All orders", navis::url::list::<Orders>())])
        .add(
            RecordList::<Orders>::new()
                .query(|orders| orders.filter(Order::is_paid.eq(false)))
                .columns((Order::reference, Order::created_at))
                .default_sort(Order::created_at, Direction::Descending)
                .per_page(PageSize::Rows(5)),
        ))
}
```

| | What it does | Default |
|---|---|---|
| `.query(\|orders\| ..)` | narrows the records. Of those it keeps the list shows the ones the resource's `fn query` gives the user, so it can't show more than the table would | every record the user sees |
| `.columns((Order::reference, Order::customer))` | which of the table's columns, in this order: one to eight, also those the user hid in the table. A relation to many records names every column the table has of it. A column worked out by `.computed(..)` can't be named | the table's, as the user arranged them |
| `.default_sort(column, Direction::Descending)` | the order | the table's |
| `.per_page(PageSize::Rows(5))` | how many at most | the table's first page |
| `.without_footers()` | leaves out what the table's columns [come to](tables.md#what-the-columns-come-to) under them, which is of every record the query keeps, not of the few shown | the columns' footers |

A column of another model doesn't compile. One the table doesn't show stops the page in a debug
build; a release build leaves it out and logs it.

Who may do what is the resource's to say, as in its table. A user who may not see the resource gets
no list, nor the section, card or grid around it when it holds nothing else: the heading and the
buttons go too. Around a live block put the section in the handler, as above, so that it goes
with a block that loads later too.

An action's question, form and notice work as in the table, and bring the user back to this page,
with its filters; so does saving the record's form. While the user has a row's menu open or a question
to answer, a live block doesn't refresh under them.

The list has no search, filters, pages or bulk actions: those are the table's, and a link such as
"All orders" leads there. An empty list says so. It costs one query for its rows, and one for each
relation its columns show; nothing is counted. It goes among the blocks of a page or of a resource's
screen, not in a header, among a form's fields or in another block's actions or footer.

## Translations

Every caption you write is translated by the panel as it draws the page, the way a column's or
an action's label is: the page's title and description, a button's label, tooltip and
question, the heading and description of a section, a callout and an empty state, a heading, a
stat's label and description, a chart's heading and series, a detail's name, hint, helper and placeholder, a step's name and
note, and a notice's title and link. Write them in English and put their translations in your
`lang/*.json`; a text with no translation is shown as it is written.

Values and free text are not translated, because they may be data: a customer's name, a
product called "Feature". That is a `Text`'s content, a detail's value, a badge, a stat's
figure, the name of a chart's row and a notice's body. Translate those yourself with `cx.text(..)` when they are words of
yours, and do the same for a caption put together with a value:
`Page::new(format!("{} {}", cx.text("Packing"), order.number))`. A caption already translated
with `cx.text(..)` comes through unchanged.

## Pages of a resource and of a record

A page may belong to a resource: `resource = Orders` puts it under the resource's address and
breadcrumbs, and only the users who see the resource may open it. Its context names the record
when the page is about one, and the page is at `/admin/orders/{id}/packing`:

```rust
#[navis::page(resource = Orders, slug = "packing", label = "Packing", allowed = packable)]
async fn packing(cx: RecordContext<User, Order>) -> navis::Result<Page> {
    let order = cx.record();
    Ok(Page::new(format!("Packing {}", order.number)).add(Detail::new("Lines", order.number.clone())))
}

fn packable(cx: &RecordContext<User, Order>) -> bool {
    cx.record().status == OrderStatus::Paid
}
```

The record is read through the resource's scope and allowed by its policy's `view`; `allowed`
then takes the page's context by reference, with the user and the record. Once a resource has pages of a record, the record's own
page, as "Overview", and those pages show as tabs above them, each tab for those who may open
it. Each of those pages has the record's header, as its Overview does: **Edit**, the actions
offered on the record, **Delete** and, opened from the table, the arrows to the same page of the
records before and after it there; the page's own `.actions(..)` follow. A
page of the resource itself takes a `PageContext` and is at `/admin/orders/import`. A resource's
pages aren't in the menu, so they take no `group`, `sort` or `badge`. Under a resource `create`,
`export`, `edit`, `actions`, `bulk` and `fields` are the panel's own addresses, so a page there
doesn't compile.

## Pages with a key

A page of one row that isn't a record, such as a trace kept in another database or a mail on
disk, takes the end of its address as the framework's `Params`, of any type the address can be
read as. The page is at `/admin/trace/{key}`, and an address whose key can't be read, or none at
all, is a 404:

```rust
#[navis::page(label = "Trace")]
async fn trace(_cx: PageContext<User>, Params(id): Params<String>) -> navis::Result<Page> {
    let trace = Trace::find(&id).await?.ok_or_else(|| laravel::abort(404))?;
    Ok(Page::new(trace.name).add(Waterfall::new(trace.took)))
}

fn open(id: &str) -> Button {
    Button::link("Open", navis::url::page_for::<trace>(id))
}
```

Such a page is reached by links, not by the menu, so it takes no `group`, `sort`, `under` or
`badge`, and `url::page::<trace>()`, an address without its key, doesn't compile. Its forms and its
[table of rows](tables.md#on-a-page) work at its address as on any page, and a form's handler may take the `Params`
too.

Two keys are taken by the addresses every page and resource has: `/admin/trace/create` and
`/admin/trace/export` never reach the page, so a key that may be `create` or `export` needs a prefix
or another form, such as `/admin/trace/t-export`.

## Blocks that load later or refresh

A `Live` block has a handler of its own: an `async fn` that takes any extractors, as a page does,
and gives a block, or a `Vec<Block>` for several. It is drawn with the page, unless you say
otherwise:

```rust
#[navis::page(label = "Today")]
async fn today(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Today in the shop")
        .add(Live::new(waiting).refresh(Duration::from_secs(30)))
        .add(Live::new(sales).lazy().placeholder_height(Height::Medium)))
}

async fn waiting() -> navis::Result<Stat> {
    let orders = Order::query().count().await?;
    Ok(Stat::new("Waiting", orders))
}

async fn sales(cx: PageContext<User>) -> navis::Result<Vec<Block>> {
    Ok(vec![
        Heading::new("Sales").into(),
        Stat::new("Paid", cx.money(2061.5, Currency::USD)).into(),
    ])
}
```

- `.lazy()` fetches it after the page, when the user scrolls to it: for a slow block, or one far
  down. `.placeholder_height(..)` is the room kept for it meanwhile.
- `.refresh(Duration)` fetches it again at that pace, a second at the least, while the browser's
  tab is seen. The focus stays where it is, and a screen reader isn't told of each change. A page
  that refreshes keeps its user signed in.

A fetch asks the page's own address: the page's function runs again, the block is found in what
it built, and only that block's handler runs. So the page's `allowed`, its filters and a
`.when(cx.user().is_admin, ..)` around the block hold for the fetch too: a block the user doesn't
get on the page can't be fetched. It also means the page's function runs once for each fetch, so
on such a page keep the queries in the live blocks, and the function free of side effects.

A block is known by its handler's name, and a second one with the same handler by its place after
the first; a closure goes by the function it is written in. On a record's page a handler may take
the page's `RecordContext`, and the record is read again for it.

When a handler fails, the error is reported as any other, and the block shows a short message with
"Try again" in its place; the rest of the page stays. Without the script a lazy block is a link
that draws everything with the page, and nothing refreshes.

A form goes on the page itself, not in a live block, and a live block not in the actions or the
footer of another block. On a resource's screens, in a page's header and inside another live
block, it is drawn at once and doesn't refresh.

## The dashboard

Without a page of yours the panel's own address, `/admin`, greets the user and shows the resources
they may open, each with how many records they see. `#[navis::page(dashboard)]` puts your page
there instead, built of blocks as any other:

```rust
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    Week,
    Month,
    Year,
}

#[laravel::query]
#[derive(Serialize, navis::Fields)]
pub struct SalesPeriod {
    #[default = Period::Month]
    pub period: Period,
}

#[navis::page(dashboard)]
pub async fn home(cx: PageContext<User>, Query(chosen): Query<SalesPeriod>) -> navis::Result<Page> {
    Ok(Page::new("Today in the shop")
        .add(InputForm::new().filters(&chosen).field(SalesPeriod::period).buttons())
        .add(Live::new(waiting).refresh(Duration::from_secs(30)))
        .when(cx.user().is_admin, |page| page.add(Live::new(sales).lazy()))
        .add(Shortcuts::new()))
}

async fn waiting() -> navis::Result<Stat> {
    Ok(Stat::new("Waiting", Order::query().count().await?))
}

async fn sales(Query(chosen): Query<SalesPeriod>) -> navis::Result<Block> {
    let days = sales_by_day(chosen.period).await?;
    Ok(Chart::line("Sales", days, |day| day.name.clone())
        .series("Paid", |day| day.paid)
        .money(Currency::USD)
        .into())
}
```

It is the menu's first entry, named "Dashboard" unless the page has a `label`, with an `icon` of its
own if you like, and it takes no other setting. Everyone who signs in lands on it, so it has no
`allowed`: leave out what a user may not see with `.when(..)`, as above, and a live block left out
can't be fetched either. `url::page::<home>()` is its address. A panel has one dashboard; a second
one stops it at start, and any other such page is a page with an address of its own.

The records a dashboard shows, such as the latest orders, are a
[`RecordList`](#records-of-a-resource): the resource's own table, narrowed.

`Shortcuts::new()` is the panel's own cards of the resources as a block, for any page. It costs a
count query for each resource.

### Filters of a page

`InputForm::new().filters(&chosen)`, in the place of `.run(handler)`, is a form that filters its
page. What is chosen goes into the page's address, `/admin?period=week`, so a link and the back
button keep it. The page's function and its live blocks read it there as the framework's `Query`:
the form's fields are those of the `#[laravel::query]` struct, with the options any form's fields
take. It works on every page of your own.

- With the script a change applies at once and in place: the focus, the scroll and a form with
  changes not saved stay. Without it the form has an "Apply" button, whose text is
  `.submit_label(..)`. While something else than the defaults is chosen, "Reset" goes back to them.
- Give every field a fallback: `#[default]`, `#[default = ..]` or an `Option`. The framework then
  reads a missing, blank or wrong value, `?period=decade`, as the fallback, and the form shows it, so
  no address breaks the page. A required field answers with a 400, at the page's plain address
  too, and a debug build stops at a form that has one.
- The address holds what the boxes send, and the framework reads it as it is. So a file, a
  password, an amount with a money kind and a moment (`Timestamp`), which would be in UTC,
  can't be filters, and the page that draws one says so: take a number or a `Date`.
- A form with `.run(..)` on the same page keeps the filters: its handler may take the `Query` too, and
  the page comes back with them.
- The fields stand in a row; `.columns(..)` lays them out in columns, as in any form.

Another `Query` struct on the page, or a value read with `cx.query("tab")`, keeps its place in the
address when the filters change.

## Addresses

A link or a redirect to a screen of the panel is built from types, in `navis::url`, so a renamed
resource or page, or a record of another model, doesn't compile, and the panel's path goes in
front by itself:

```rust
fn links(order: &Order) -> Vec<Button> {
    vec![
        Button::link("Orders", navis::url::list::<Orders>()),
        Button::link("New order", navis::url::create::<Orders>()),
        Button::link("Open", navis::url::record::<Orders>(order)),
        Button::link("Edit", navis::url::edit::<Orders>(order)),
        Button::link("Pack", navis::url::record_page::<packing>(order)),
        Button::link("Reports", navis::url::page::<reports>()),
    ]
}
```

`record` leads to the record's own page, or to its form when the resource has none
(`without_view()`). A page goes by the name of its function: `#[navis::page]` also gives that
name to a type, which `url::page` takes for a page of the panel or of a resource, and
`url::record_page` for a page of one record, with the record, and `url::page_for` for a page
[with a key](#pages-with-a-key), with the key. Each gives a `PanelAddress`, which
`link(..)`, `Done::redirect(..)` and a notice's link take as they take a `String`. A link out of
the panel stays a string.

## A form on a page

`InputForm::new().run(handler)` is a form of the fields of your `#[laravel::input]` struct, and
the handler that takes what it sends. The handler is an `async fn` as a page is: beside the
page's context it takes any extractor, and last the input struct, which is how the form knows
its fields. What it sends is checked by the struct's rules first: what breaks them goes back to
the page with what is wrong under each field; what keeps them reaches the handler, whose `Done`
answers with a notice, or `Done::redirect(..)`:

```rust
#[navis::page(slug = "settings")]
async fn settings(_cx: PageContext<User>) -> navis::Result<Page> {
    let current = Settings::find(1).await?;
    Ok(Page::new("Settings").add(InputForm::new().run(save_settings).fill(current)))
}

async fn save_settings(_cx: PageContext<User>, input: SiteSettings) -> navis::Result<Done> {
    input.save().await?;
    Ok(Done::notice("Saved"))
}
```

`.fill(..)` starts the form from anything with fields of the same names, such as a model;
`.columns(..)` and `.submit_label(..)` change its layout and its button. Its fields take the
options a resource's form gives them, named with `#[derive(navis::Fields)]` on the input struct,
so a misspelled field doesn't compile:

```rust
#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Message {
    #[validate(required)]
    pub subject: String,
    pub body: String,
}
```

```rust
InputForm::new()
    .run(send_message)
    .field(Message::subject).label("Title").placeholder("What it is about")
    .section("Text")
    .field(Message::body).textarea().wide().helper("Plain text")
```

`.label`, `.helper`, `.placeholder`, `.textarea()`, `.wide()`, `.span(..)`, `.section(..)`,
`.description(..)`, `.columns(..)`, and the tabs, steps and fieldsets of the forms guide
(`.tab(..)`, `.step(..)`, `.fieldset(..)`, a section's `.collapsible()`) work as on a resource's form, and are checked as there
when the code compiles: a field's option follows its field right away, `.textarea()` only a field
of text, `.description(..)` right after `.section(..)`, `.columns(..)` before the first field (the
form's) or right after `.section(..)` (the section's), and a section with no field after it
doesn't compile. `.run(..)`, `.fill(..)` and `.submit_label(..)` are the form's own settings and
go anywhere but between a field and its options. `.run(..)` and `.field(..)` may come in either
order: both tell the form its input struct. A page takes a form only once it has its handler: a
form without `.run(..)` would accept nothing, so it doesn't compile. A function of your own that
builds the fields and leaves `.run(..)` to its caller returns
`InputForm<Message, impl Complete, NotRun>` (`navis::block::NotRun`); one that gives the handler
returns `InputForm<Message, impl Complete>`. A page of a resource or of a record takes a form the
same way, its handler taking the same context as the page:

```rust
#[navis::page(resource = Customers, slug = "message")]
async fn message(_cx: RecordContext<User, Customer>) -> navis::Result<Page> {
    Ok(Page::new("Message")
        .add(
            InputForm::new()
                .run(send_message)
                .field(CustomerMessage::body)
                .textarea()
                .wide(),
        )
        .add(InputForm::new().run(change_email).submit_label("Change")))
}

async fn send_message(
    cx: RecordContext<User, Customer>,
    mailer: Inject<Mailer>,
    input: CustomerMessage,
) -> navis::Result<Done> {
    mailer.send(&cx.record().email, &input.body);
    Ok(Done::notice("Sent"))
}
```

### Several forms on a page

A page may hold several forms, each with its handler, as above. Each form sends to the page's
own address with a hidden `_form` naming it by its handler (`send_message`, `change_email`),
so a form shown only sometimes doesn't mix the others up; the panel runs the page's function
again to find that form and hands what it sent to its handler. What is wrong and what was typed come back to that form only, even when
another form has a field of the same name. Since the page's function runs again for each
form sent, keep it free of side effects such as sending mail.

## Notices

A notice pops up in a corner and goes. Send one from anywhere in a request of the panel: a page,
a form's handler, the blocks of a screen, or code they call. It shows on the page being drawn,
or on the next one when the request goes back somewhere. An action answers with
`Done::notice(..)` instead.

```rust
Notice::new("Ship delayed")
    .body("Storm in the bay")
    .color(Color::Warning)
    .icon(Icon::Ship)
    .closes_after(Duration::from_secs(10))
    .link("Track it", navis::url::record::<Orders>(order))
    .size(Size::Large)
    .send();
```

`.actions([..])` puts buttons in it, links and buttons that run an action on a record, such as
"Undo" (see [Actions](actions.md#running-it-from-elsewhere)):

```rust
Notice::new("Archived").actions([
    Button::action(UNARCHIVE, &product).label("Undo"),
    Button::link("All products", url::list::<Products>()),
])
```

`.markdown(..)` in place of `.body(..)` formats what is under the title: bold, lists, links, code. No
script or style gets through, so it may hold what a user wrote:

```rust
Notice::new("Products imported")
    .markdown("**9,988** saved, **12** to fix:\n\n- 8 without a price\n- 4 with a taken SKU")
```

Its title, its link's text and its buttons' labels are translated; its body is free text, shown
as written, so `cx.text(..)` translates it when it is words of yours. Good news closes after six
seconds; bad news and a notice with buttons stay until they are closed or another page opens,
unless the notice says `.closes_after(..)` or `.stays_open()`. Without the script the notices
show as callouts above the page. Notices pop up in the top corner at the end, over the top bar,
and at the foot of a narrow window, such as a phone's. A tall one reaches the page's buttons under the bar. The panel sets another place, and how
long good news stays: `.notice_position(NoticePosition::BottomEnd)` and
`.notices_close_after(Duration::from_secs(5))`.

### The bell

A notice that should wait until its user reads it is kept in the database, and a bell in the top bar
lists it. Turn the bell on for the panel:

```rust
Panel::<User>::new().bell()
```

and make its table in a migration, such as
`database/migrations/2026_12_24_000001_create_navis_notices_table.rs`:

```rust
navis::notices_table!();
```

Then keep a notice for a user with `keep_for`, from anywhere: a form's handler, a queued job, a
command. It is the same `Notice`:

```rust
let notice = Notice::new("New order")
    .body(&order.number)
    .link("Open", navis::url::record::<Orders>(&order));
for manager in &managers {
    notice.keep_for(manager).await?;
}
```

- The bell shows how many the user hasn't read. The number is new on every page, and every 30 seconds
  while one is open and in sight and the user has done something in it in the last ten minutes.
- Its list has the latest eight; "All notifications" is a page of all of them, and what the bell leads
  to without the script. A click on a notice with a link marks it as read and goes where the link leads;
  the dot marks one as read and stays.
- A notice is its user's only: nobody else can open it or mark it.
- Its title and its link's text are translated for whoever reads it. How long it stays open is for
  a notice that pops up, and doesn't matter here. One that follows a batch with `.progress(..)` can't be kept.
- A notice that was read is kept for 30 days, one that wasn't for 90. The old ones go when a new one
  is kept for the same user.

## Blocks on a resource's screens

A resource's standard screens take blocks of your own too, without a template: its list, its
create and edit pages, and a record's own page. Each has four places: `header`, after the
screen's own buttons; `above` and `below` its content; and `aside`, beside it on a wide screen
and under it on a phone.

```rust
fn screens(screens: Screens<Order>) -> Screens<Order> {
    screens
        .list(|list| {
            list.header(Button::link("Reports", navis::url::page::<reports>()))
                .above_using(async || {
                    let placed = Order::query().count().await?;
                    Ok(vec![Stat::new("Orders", placed).into()])
                })
        })
        .record(|record| {
            record
                .aside_width(Width::Medium)
                .aside_using(async |cx: RecordContext<User, Order>| {
                    let number = cx.record().reference.clone();
                    Ok(vec![Callout::new(number).color(Color::Info).into()])
                })
        })
}
```

`.above(block)` shows the same block on every visit; `.above_using(async |..| ..)` works its
blocks out on each one. The same pair exists for every place: `header` and `header_using`,
`below` and `below_using`, `aside` and `aside_using`. Its closure is a handler, as a page is: it
takes any extractors, such as `PageContext<User>` or `Inject<Stats>`, or none at all. On the edit
page and the record's page `RecordContext<User, Order>` gives the record (`cx.operation()` says
`Update` and `View`); on the list and the create page there is no record, and a `RecordContext`
doesn't compile, nor does one of another model. A screen opened in a dialog shows its own content
only.

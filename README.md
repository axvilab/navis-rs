<p align="center"><img src=".github/logo.png" alt="" width="128" height="128"></p>

<h1 align="center">Navis</h1>

<p align="center">
  <a href="https://crates.io/crates/navis"><img src="https://img.shields.io/crates/v/navis.svg" alt="crates.io"></a>
  <a href="https://docs.rs/navis"><img src="https://img.shields.io/docsrs/navis" alt="docs.rs"></a>
  <a href="https://github.com/axvilab/navis-rs/actions/workflows/ci.yml"><img src="https://github.com/axvilab/navis-rs/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://github.com/axvilab/navis-rs/actions/workflows/ci.yml"><img src="https://img.shields.io/endpoint?url=https://raw.githubusercontent.com/axvilab/navis-rs/badges/coverage.json" alt="Lines of Rust the tests run"></a>
  <a href="#license"><img src="https://img.shields.io/crates/l/navis.svg" alt="MIT or Apache-2.0"></a>
</p>

An admin panel for [Laravel Rust](https://crates.io/crates/laravel-rust). Describe a model as a
resource and Navis serves its table, forms, filters and actions, with nothing to build on the
front end: server-rendered pages, htmx, and one script of its own.

**[Live demo](https://navis.axvi.dev)**: a little shop to click through, with the password already
filled in; it resets every hour. **[Documentation](https://axvi.dev/projects/navis/docs)**.

<p><img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/navis-demo.gif" alt="Navis in use: signing in, the dashboard with charts, searching and sorting products, a stock change in the table, Ctrl+K search, a form that shows an error under the field and saves, and the dark theme"></p>

> **Early release.** Navis works and is tested on SQLite, PostgreSQL and MySQL, but the API may
> still change between 0.x releases.

## Why Navis

- **A resource in a few lines.** The table and the form come from the model; you change only what
  you want to.
- **No front-end build.** No Node, no npm, no React. The core of the panel (sign-in, navigation,
  lists, search, filters, forms, actions) works even without JavaScript; the script makes it
  quicker, it isn't required.
- **Typed all the way.** Columns and fields name the model's own columns, colours and icons are
  enums, money takes an ISO 4217 currency: a typo doesn't compile.
- **Strict by default.** Every page is sent with a strict Content-Security-Policy, every action is
  checked against the model's policy on the server, and the panel renders under strict templates.
- **Tested as it is used.** Every change is checked on SQLite, PostgreSQL and MySQL, and the panel is
  clicked through in Chrome: at a desktop's and a phone's width, and with JavaScript switched off.
- **Twelve languages built in**, with the right plural forms and the language's own number and
  date formats.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/products-dark.png">
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/products-light.png" alt="The products table of the demo: pictures, a column group, cells changed in place, badges, lists of related records and row actions">
</picture>

## Quick start

```toml
[dependencies]
navis = { version = "0.12", features = ["postgres"] } # or "mysql", "sqlite"
```

Say who may enter, in `src/models/user.rs`:

```rust
use navis::PanelUser;

impl PanelUser for User {
    fn name(&self) -> String { self.name.clone() }
    fn email(&self) -> String { self.email.clone() }
    fn can_access_panel(&self) -> bool { self.email.ends_with("@example.com") }
}
```

Add the panel in `src/app.rs`, after `.with_auth(..)`:

```rust
use laravel::model::create;
use navis::{NewUser, Panel};
```

```rust
.with_providers(|providers| {
    providers.add(Panel::<User>::new().make_user(async |new: NewUser| {
        create!(User { name: new.name, email: new.email, password: new.password }).await
    }));
})
```

Then `laravel migrate`, and `laravel navis:user` makes the first user. The panel is at `/admin`.

Describe a model. With nothing else, Navis builds its table and form from the model and writes
through your `#[laravel::input]` struct, so your validation rules apply. `laravel navis:resource Post`
writes the file for you, the struct with its rules read from the table:

```rust
use navis::Resource;

pub struct Posts;

#[navis::resource(input = StorePost)]
impl Resource for Posts {
    type Model = Post;
}
```

Change what you need:

```rust
#[navis::resource(input = StorePost)]
impl Resource for Posts {
    type Model = Post;

    fn table(t: Table<Post>) -> Table<Post> {
        t.column(Post::title).searchable().sortable()
            .column(Post::status).badge()
                .color_for(Status::Published, Color::Success)
            .column(Post::published_at).since()
            .filter(Post::status)
            .export_csv()
    }

    fn actions(a: Actions<Post>) -> Actions<Post> {
        a.row(Action::new("Publish").icon(Icon::Send)
            .confirm("Publish :title?")
            .allowed(|cx: &RecordContext<User, Post>| cx.record().author_id == cx.user().id)
            .run(async |cx: RecordContext<User, Post>| {
                let mut post = cx.into_record();
                post.update().status(Status::Published).await?;
                Ok(Done::notice("Published"))
            }))
    }
}
```

Navis needs Rust 1.99 and Laravel Rust 0.5.

## What it does

**Tables.** Columns from the model or chosen by you: text, badges with colours and icons, money,
numbers, dates and "3 days ago", booleans, pictures, colours, computed columns, descriptions,
tooltips, copy buttons.
Enums read in words, dates and times in the language's own format. Search with a configurable
debounce, sorting, pagination, column groups, and a column manager where users hide, show and
drag columns. A sticky actions column keeps row actions in reach on wide tables and phones.
Under the columns stand their sums, averages and ranges over every record the list finds, and
rows can be gathered in groups with totals of their own.

**Changes in the table.** A switch, a select or a box in the cell saves one value through the
same input struct and policy as the form, and rows can be dragged into an order that is kept.

**Tabs.** Conditions with a name over the list, each with its count, the open one in the address.

**Filters.** By column type and by relation, kept in the address, one menu and a chip for each
active filter. A filter can start set, such as the last 30 days, and a list can open as its user
left it.

**Forms.** Generated from the model and your input struct: text, numbers, money, selects, toggles,
dates and times, Markdown with preview, files and images, tags, repeating rows, key-value pairs,
sections, tabs and steps, laid out in one to four columns. A field can wait for another field's
value, or offer only what fits it, such as the addresses of the chosen customer.
Selects of many values come with a search box, and dates and times with a calendar in the
panel's language. Open as a page, a modal or a slide-over. Validation errors appear under their
fields.

**Relations.** Belongs-to, has-one, has-many, many-to-many, has-many and has-one through
others, and morph relations, where a note may be about an order or a product. Pickers choose a related record with search, load more as the list scrolls, and can
create or change the record in its own form without leaving yours. A record's has-many and
many-to-many records are listed under its form, where records are attached and detached; a
related record of one shows as a card under it. An order's form can write its lines too, as rows
saved together with it. Tables show related records'
titles and columns, counts, totals and other aggregates, and filter by them. Related records
always go through their own resource, so its scope and policy hold everywhere.

**Record pages.** Every record has a read-only page laid out like its form, each value shown as
the table shows it, with its cards and related lists under it; or it opens in a modal or a
slide-over. Opened from the table, it leads on to the next record there. The resource's policy
decides who may read it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/record-dark.png">
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/record-light.png" alt="A customer's page: values, the card of the last purchase and the tabs of orders and lines">
</picture>

**Actions.** On one record, on the selected rows or all that match the filters, and as a button
inside a form field (for example "Generate a SKU"). An action can ask for confirmation, ask
questions through its own form, dispatch a queued job, and is allowed only where the model's
policy allows it. A policy that says why not shows the button disabled, with the reason. Delete is
one of them.

**Export.** CSV of the current table, with its search, filters, sort and visible columns, streamed
in chunks so large tables don't fill memory, or of the rows selected.

**Import.** Records added and changed from a CSV file, each row through the resource's form, so its
rules and policy hold. Every row is checked before anything is written, and the rows that weren't
saved come back as a file that says why.

**Saved views.** A list with its filters, order and columns under a name, opened again with one
click. A user can have the list open with one of them, and those you allow share theirs with everyone.

**Rows from elsewhere.** The same table over rows that aren't records: another database, an API, a
file or a list in memory. You read a page of rows; the panel draws the search, filters, tabs, sort,
pages and the download, and a table that asks for what your rows can't do doesn't compile.

**Scoping.** A resource can say which records a user sees; lists, exports, actions, edits and
every relation named in `relations(..)` that leads to it follow it. A foreign key whose relation
isn't named is a plain field: the input struct's rules decide what it may hold. A column, a
filter or a field can be kept to some users: for the others it doesn't exist, in the CSV and the
search too.

**Search.** One box for the whole panel, also on Ctrl+K: the records of every resource by its own
searched columns, scope and policy, the resources and pages by name, and results of your own.

**Shell.** Light and dark themes, three densities, sidebar or top navigation, notifications,
error pages in the panel's look.

**Tests.** `navis::testing` opens the panel's lists, forms and actions in your application's own
tests, as a user of your choice; a field or a column of another resource doesn't compile.

The guides in [`docs/`](docs) describe [tables and filters](docs/tables.md), [forms](docs/forms.md),
[relations](docs/relations.md), [actions](docs/actions.md), [record pages](docs/record-pages.md),
[pages of your own](docs/pages.md), [the user's account](docs/account.md),
[the panel's search](docs/search.md), [the console commands](docs/commands.md), among them one that
makes the first user, [testing the panel](docs/testing.md), and
[writing a plugin](docs/plugins.md).

<p>
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/dashboard-light.png" alt="The dashboard of the demo: a filter for the period, figures with trends, charts and the latest orders" width="49%">
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/orders.png" alt="Orders in tabs, grouped by customer, with the sum and the average of each group" width="49%">
</p>
<p>
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/form.png" alt="An order's edit page: tabs, and the order's lines as rows of the form" width="49%">
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/create.png" alt="Creating a product in a modal, with the SKU filled by the field's Generate button" width="49%">
</p>
<p>
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/slide-over.png" alt="Editing a product in a slide-over over the table" width="49%">
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/action.png" alt="The Restock action's dialog asking how many items came in" width="49%">
</p>
<p>
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/bulk.png" alt="Three rows selected and the bar of bulk actions, with a choice of all the records that match" width="49%">
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/filters.png" alt="The filter menu with the price filter's form unfolded" width="49%">
</p>
<p>
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/columns.png" alt="The column manager: a column group, hidden columns and drag handles to reorder" width="49%">
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/empty.png" alt="An empty search result with buttons to clear the search or the filters" width="49%">
</p>
<p>
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/language.png" alt="The products table in Ukrainian" width="49%">
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/density.png" alt="The table at compact density, with the user menu open: theme, density and language" width="49%">
</p>
<p align="center">
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/phone-list.png" alt="The products table on a phone" width="32%">
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/phone-menu.png" alt="The navigation drawer open on a phone" width="32%">
  <img src="https://raw.githubusercontent.com/axvilab/navis-rs/main/docs/screenshots/phone-form.png" alt="A product's edit page on a phone" width="32%">
</p>

## Languages

The panel speaks English, German, Spanish, French, Italian, Japanese, Dutch, Polish, Brazilian
Portuguese, Turkish, Ukrainian and Simplified Chinese. Each language is one JSON file in
`navis/lang/`, keyed by the English text.

```rust
Panel::<User>::new()
    .languages([Language::Uk, Language::En, Language::De]) // the first is the default
    .translations(Language::Uk, include_str!("../lang/uk.json")) // your resources' words
```

If a translation reads wrong or stiff in your language, corrections are welcome: open an issue or
a pull request against that file.

## Pages of your own

A page of your own is built of blocks in Rust, with no HTML, and lands in the menu:

```rust
const SALES: MenuGroup = MenuGroup::new("Sales").icon(Icon::Wallet);

#[navis::page(icon = Icon::ChartColumn, group = SALES, allowed = admins)]
async fn reports(cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Reports")
        .add(Grid::new(Columns::Three)
            .add(Stat::new("Orders", 155).trend(Trend::up("12%")).color(Color::Success))
            .add(Stat::new("Paid", cx.money(206179.83, Currency::USD))))
        .add(Section::new("Low stock").add(Text::new("Braided dock line — 0"))))
}
```

Sections, grids, rows, cards, headings, text, buttons, badges, callouts, empty states,
figures and details, each with its options and the same settings for spacing, width, columns
and screens: [the guide](docs/pages.md). The same blocks go above, below, beside or in the
header of a resource's list, form and record page, among a form's fields
(`form.block(Callout::new(".."))`), and a page or a resource puts a badge beside itself in the
menu. The panel builds its own record pages and forms from them too. A page may also belong to
a resource, `/admin/orders/import`, or to one record, `/admin/orders/{id}/packing`, where it
shows as a tab beside the record's page and form, and any page may hold forms of your input
structs, each with the handler that takes what it sends.

## Theme

The panel's look is set in Rust, with nothing to build: colours, fonts, corners and width
become CSS variables on every page.

```rust
use navis::{Height, Width};
use navis::theme::{Font, Logo, Mode, Radius, Theme};

Panel::<User>::new()
    .logo(Logo::new("/img/logo.svg").dark("/img/logo-dark.svg").height(Height::Large))
    .favicon("/favicon.svg")
    .theme(Theme::new()
        .primary("#16a34a")                                // one colour per role of `Color`:
        .neutral("#71717a")                                // primary, neutral, success,
        .success("#0d9488")                                // warning, danger, info
        .frame("#1c1917")                                  // the menu and what is around the page
        .font(Font::file("Inter", "/fonts/inter.woff2"))   // served by your app, no other host
        .radius(Radius::Round)
        .content_width(Width::Medium)
        .default_mode(Mode::System)
        .stylesheet("/css/admin.css"))
```

A colour the code keeps in a `const` is written `Rgb::hex("#16a34a")` (`navis::theme::Rgb`),
so a mistyped one doesn't compile; a text given to the theme is checked at start.

Sizes are said the same way everywhere: a named step first, `Width::Medium` or
`Height::Large`, and an exact length only when it must be, `Width::exact(Length::px(480))`
or `Length::rem(2.0)` wherever a width or a height is taken.

Every gap, padding and margin of the panel is a step of one scale, `--nv-space-1` to
`--nv-space-10`, and every colour a `--nv-*` variable, so your own stylesheet can change any
of them.

## Content-Security-Policy

The panel's pages are sent with a strict Content-Security-Policy: scripts, styles and pictures
come from your application's own origin. A picture from another host, such as one in a Markdown
field (`![](https://cdn.example.com/a.png)`), is blocked until you allow that host:

```rust
use navis::csp::{Csp, Source};

Panel::<User>::new()
    .content_security_policy(Csp::new().img(Source::host("cdn.example.com")))
```

`Csp` also adds sources for scripts, styles, fonts, requests and frames, and a `report_uri`.

Navis also works with strict templates: an application may set MiniJinja's
`UndefinedBehavior::Strict` in its views hook, and every Navis page still renders.

## Extensions

Crates named `navis-*`, kept in this repository, add to Navis what not every panel needs:

- [`navis-duckdb`](https://github.com/axvilab/navis-rs/tree/main/navis-duckdb): tables over DuckDB queries, through
  [laravel-duckdb](https://crates.io/crates/laravel-duckdb). Search, filters, sort, footers, groups
  and pages are answered in SQL by DuckDB itself, never by reading every row.

## Support

If Navis saves you time, you can support its development by getting one of my books. They're about Rust and Laravel Rust, written for Laravel developers: [axvi.dev/books](https://axvi.dev/books).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option. The third-party files the crate ships (htmx, its morph extension, Tom Select,
Vanilla Calendar Pro, Chart.js, the Lucide icons) are listed with their licenses in
[`navis/THIRD-PARTY-LICENSES`](navis/THIRD-PARTY-LICENSES).

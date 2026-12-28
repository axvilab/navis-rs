# Changelog

All notable changes to Navis are written down here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the versions follow
[Semantic Versioning](https://semver.org/) (0.x: the API may still change between minor versions).

## [Unreleased]

## [0.13.1] - 2026-12-28

### Added

- `Panel::two_factor()` adds two-factor authentication (2FA), and you don't write any pages for it. Users scan a QR
  code in their profile and save their recovery codes, and the panel asks for a code after the password. It needs
  Laravel Rust's `two_factor` field and column, and `.discover("navis")` after `auth.session(..)`
  ([guide](docs/account.md#two-factor-authentication-2fa)). Without it the panel works as before.

### Changed

- A page's form shows a `Password` field named `code` as text, since it is a one-time code.
- `two-factor-challenge` is one of the panel's own addresses, so a page or a resource can't be at it.

## [0.13.0] - 2026-12-27

### Added

- `Table::empty_state("Your catalogue is empty", "Add the first product or import a price list.")`: what a list says
  while it has no records. An empty list now offers its "New" and "Import" buttons right there.
- Two people who edit one record keep what each of them changed. A field both changed is asked about, with what the
  other wrote, and saving again keeps one's own. The last one to save replaced everything before.

### Changed

- Laravel Rust 0.7 is required. Its
  [upgrade guide](https://github.com/laravel/rust-framework/blob/v0.7.0/docs/upgrade.md) names what changes in an
  application: some tables' default names, for one, and `table.ip_address(..)`, which makes an `inet` column on
  PostgreSQL. A `String` field can't read that column, so the lists and forms of such a model fail: make the field an
  `IpAddr`.
- `navis-duckdb` needs laravel-duckdb 0.6.
- Signing in to one account is limited to five attempts a minute from one network by Laravel Rust itself, beside the
  panel's limit for an address. `Panel::login_attempts(..)` and `Panel::without_login_limit()` change the panel's limit
  alone. The form says how long to wait under the email.
- A user with Laravel Rust's two-factor authentication on gives a code after the password: the panel sends them to the
  application's page for it, and they come back signed in. The password alone opens no page of the panel.
- A wrong password is said in the reader's language.
- `navis:resource` names a model and its table by Laravel Rust's new rules: `feedback` rather than `feedbacks`, `data`
  rather than `datum`. A table under its old name is given with `--table`.

## [0.12.3] - 2026-12-24

### Added

- `Table::import_csv(Import::new())`: records from a CSV file, each row through the resource's form. The file's encoding,
  separator and columns are found and can be changed, every row is checked before anything is written, and the rows not
  saved come back as a file that says why. `Import::new().match_by(Product::sku)` changes the records there are, and
  `.update_only()` adds none.
- `Panel::saved_views()`: a list with its tab, search, filters, order, groups, page size and columns saved under a name
  and opened again with one click. Each user has their own, and may have the list open with one of them.
  `Panel::share_views(|user| user.is_admin)` lets some users share theirs with everyone. Needs a migration with
  `navis::views_table!();`; `Table::without_saved_views()` leaves out one list.

### Changed

- While rows are selected, what is done with them stands in the place of the list's search and buttons, so the rows
  don't move as one is selected and "Export" there is the only one, of the selected. A button clears the selection.
- A notice at the top end pops up beside the bell and the user's menu, not over them.
- A select whose value isn't among its options any more is left empty. The browser showed the first option there, and a
  save kept it.
- A select that searches on the server finds what is typed right after a click on it. Its list could stay empty.
  Left with Escape, a list no longer opens again by itself.
- The theme and the density chosen are kept also when the user leaves the page at once.
- A record whose input struct has a `unique(..)` rule is attached to a has-many's list and detached from it. Its own
  value was said to be taken.

## [0.12.2] - 2026-12-24

### Added

- A bell in the top bar with the notices kept for each user: `.bell()` on the panel, a migration with
  `navis::notices_table!();`, and `Notice::new(..).keep_for(&user).await?` from anywhere, a queued job
  too. It shows how many aren't read, the latest ones, and a page of all of them.
- `Notice::markdown(..)`: what is under a notice's title with bold, lists, links and code, in the corner and
  in the bell.

### Changed

- Notices pop up in the top corner at the end, on the right in English, not in the middle over the list's search.
  `.notice_position(NoticePosition::TopCenter)` on the panel puts them back.

## [0.12.1] - 2026-12-23

### Added

- `Theme::frame("#1c1917")` colours the frame around the page: the menu, at the side or on top, and the
  pages before the panel. Dark or light: what stands on it is white or dark as reads better.

### Changed

- The buttons of a record's form stay in view on its page while the form scrolls, as they do in a dialog,
  without `Window::sticky_footer()`.
- A list without columns of its own starts with `updated_at` hidden; the "Columns" button shows it. Naming the column shows it as before.
- Dates, times and numbers in a list always show whole; long texts give up the room.
- A list's search is narrower on a window up to 75rem wide, so a set filter leaves the filters' menu beside it.
- A list with long texts opens and sorts faster: how wide its texts may be is worked out from the columns' widths, not tried a dozen times.
- A list lies on the page's sheet without a card of its own. Its search and filters stand together at the
  start, and what is done with it, grouping, export and columns, at the end, with their names on a wide
  window. The table's head has no band, and a set filter, the count of filters and the open page are
  neutral, so the panel's colour is left for the main button. The page's ground is white, in a panel with
  `Theme::neutral` too.
- The page is a sheet with round corners in a dark frame that holds the menu, and the open page's entry
  runs into the sheet. A menu's group is a caption over its entries, without its icon in the sidebar.
  The frame is a dark shade of `Theme::primary` when that is set, and `Theme::new().frame("#ffffff")`
  makes the menu light again. On a dark frame the brand shows the logo given with `Logo::dark`; a logo
  without one stands on a light plate.
- A table's row shows its data and one "⋯": view and edit are the first items of the menu, before the
  row's actions and delete, and a click on the row opens the record as before. Rows that offer one
  thing only show it as a button. `.row_actions(RowActions::Inline)` on a table or the panel brings
  the buttons back, and a table with `Inline` or `FirstInline(n)` looks as it did.
- The pages before the panel, signing in, a forgotten password and verifying an email address, are a
  sheet at the window's side, and beside it the initials of the panel's name fill the window in
  the panel's own dark colour, worked out from `Theme::primary` when that is set. The heading is "Good
  to see you again", in every built-in language. A copied `navis::auth.login` or `navis::auth.card`
  goes on working, on a plain ground.
- An application that keeps its own copy of `navis::resources._list` has view and edit as icons until it
  copies the template again; an action that was the only one beside them is in the menu there too.

### Fixed

- A link in the list of a form's errors, and `Shift+Tab`, no longer lead to a field hidden behind the top bar; a
  link to a choice of several puts the focus in it.

## [0.12.0] - 2026-12-22

### Added

- `.split_keys([SplitKey::Text(";;")])` says what adds a word to a list as it is typed: `Enter` alone, `Comma`,
  `Space`, `Tab`, `Char(..)` or `Text(..)`.
- Every validation message of the framework reads in the panel's language, in all the built-in ones:
  also those about two fields ("is required when Paid is accepted"), which name both by their labels.
  The application's `lang` directory rewords them and translates its own rules' messages.
- The framework's emails and other messages come translated into the built-in languages, in the
  panel and in the application's own pages.

### Changed

- Laravel Rust 0.5 is required.
- The panel sets the framework's locale to its language for each of its requests.

### Fixed

- A comma inside brackets no longer splits a word of a list: `lock("report", 120)` is one chip.

## [0.11.3] - 2026-12-22

### Fixed

- The application's own templates keep the framework's `__` and `trans_choice`, which the panel's
  took the place of.

## [0.11.2] - 2026-12-22

### Added

- `.code(CodeLanguage::Sql)` on a column of text shows it in a fixed-width font with the colours of the
  block `Code`; `CodeLanguage::Text` is the font alone, for a path or a class name.
- `.color_by(|row| ..)` works a badge's colour out from the row, such as an HTTP status's. It wins over `.color_for(..)`; `None` leaves that one.

### Changed

- `.badge()` on a `String` shows the text exactly as it is, neither in words nor translated: "GET" no
  longer reads "G e t", and "draft" no longer "Draft". An enum still shows in words.

### Fixed

- A `.mark(..)` whose SVG has no `xmlns` shows in the folded sidebar and as the tab's icon.
- The sidebar's column moves together with the sidebar as it folds, instead of jumping ahead of it.

## [0.11.1] - 2026-12-22

### Changed

- The names of a `Waterfall`'s bars have more room, break between the parts of an address instead of
  inside a word, and stop after two lines; pointing at one shows all of it. A narrow waterfall shows
  three marks on its line in place of five.
- On a wide screen, blocks beside a `Waterfall` in a `Grid` stay in sight while it scrolls.

## [0.11.0] - 2026-12-21

### Breaking

- A validation message the application wrote is shown as written. Before, the field's name in words
  in it was swapped for the field's label ("needs a bot token" became "needs a bot Bot token"); a
  message that wants the label names it itself. The framework's own messages still name the field by
  its label.

### Added

- Tables over rows that aren't a resource's records: rows of another database, a file, an API or a
  list in memory. A row derives `navis::TableRow` (`#[table_row(key)]` marks its key, and its fields
  are typed column handles, `Trace::status`); a `TableData` (`#[navis::table_data]`) gives it the same
  `Table` a resource has and reads a page of rows from a `TableAsk`: search, sort, filters, tab,
  footers, group, offset, limit and whether to count. It answers `Rows::counted(..)` or
  `Rows::more(..)`, footers with `.with_footers(..)`, and tab numbers from `count`. Each part is
  switched on by a marker (`CanSearch`, `CanSort`, `CanFilter`, `CanTab`, `CanTotal`, `CanGroup`): a
  table that asks for a part its data doesn't do doesn't compile, and a part asked for and never read
  fails the page in a debug build. The table is built and checked at start. See "Rows from
  elsewhere" in `docs/tables.md`.
- `DataTable::<Traces>::new()` shows those rows on a page, as a resource's list: search, filters and
  their chips, tabs, sorting, pages with or without a count, page sizes, the column manager, the CSV
  download at the page's address and `/export`, and a remembered state. It goes on a page of the
  application's own, of a resource, of a record, and on a page with a key. A page has one
  `DataTable`, whose state is the page's address. A read that fails shows "This could not be loaded."
  in the table's place and goes to the log. A `TableData` named like a resource stops the start.
- `AllRows::new(rows).rows(&ask)` answers a `TableData` from rows held in memory exactly as a
  resource's list answers the same address: search, every built-in filter, sort with empty values
  last, groups, footers and pages, counted or not; `AllRows::new(rows).count(&ask)` gives a tab its
  number.
- The crate `navis-duckdb` 0.1.0: a `TableData` over a DuckDB query, through laravel-duckdb.
  `navis_duckdb::rows(&ask, "SELECT * FROM traces")` and `navis_duckdb::count(..)` answer the
  search, every built-in filter, the sort, the footers, the groups and the pages in SQL, in DuckDB
  itself, and a tab keeps an `Sql` condition. Every value is a bound parameter.
- Four page blocks. `Waterfall::new(total).bar(Bar::new(label, start, took))` draws bars on a line of
  time, nested with `.depth(..)`, each with its times in words (it reads without JavaScript and to
  screen readers); `Bar` takes `.color`, `.link`, `.badge`, `.note` and `.selected()`, which marks
  the bar picked. `Code::new(code).language(CodeLanguage::Sql).copyable()` shows code coloured on the
  server for SQL, JSON, PHP, Rust, Go and Shell. `JsonView::new(&value).folded_from(2)` shows any
  serde value as a tree that folds without JavaScript. `HtmlPreview::new(html)` shows untrusted HTML,
  such as an email, in a sandboxed frame with a policy of its own; pictures from other sites only with
  `.load_images()`. See "Time, code and data" in `docs/pages.md`.
- Pages with a key: a page that takes the framework's `Params<T>` is at `/{page}/{key}`, for one row
  that isn't a record, such as a trace or a mail. It isn't in the menu;
  `navis::url::page_for::<trace>(id)` links to it, and its forms and its table of rows work at its
  address. See "Pages with a key" in `docs/pages.md`.
- `Panel::login_note("This is a test server")` puts a note above the sign-in form. Its words are
  translated as the panel's own are. See "A note on the sign-in page" in `docs/account.md`.
- The demo has a "Recent activity" page over orders and notes put together, and a "Shipping rates"
  page over a rate card held in code, whose rows open a page with a key, one for each rate.

### Changed

- A tab whose condition asks for the time or the user in `.tab(..)` still stops the start, and the
  message now names the resource and points to `.tab_using(..)`, which runs on each visit. Before, only
  the framework's message showed, with no word of the table.

### Fixed

- A panel at the root (`.path("/")`) took the addresses of its own script, of every file of `public/`
  and of every package's asset; those files are served now.
- A field shown with `.kind(PasswordKind)` and left empty on a record's form no longer writes `None`
  over the secret (a `Sometimes` keeps it); a draft never keeps it; `navis::testing` types the value
  given for it.

## [0.10.1] - 2026-12-17

### Changed

- In English the button and the form for a new record say "New product" where they said
  "Product: new record", and a picker's button to change its record says "Edit customer". Other
  languages keep their words, and so does a panel that words them itself.
- The documentation begins with "Start", and the table, the form and every field have pages with
  pictures. The longer guides stay beside them.

## [0.10.0] - 2026-12-16

### Added

- Forms that check their fields as they are filled in, by the framework's Precognition:
  `form.precognitive(true)` for a resource's or an action's form, `InputForm::precognitive` for a
  page's, `Panel::precognitive` for all of them. What is wrong with a field shows once the user
  leaves it changed, and goes as they put it right. Off by default. See "Fields checked as they are
  filled in" in `docs/forms.md`.

### Changed

- Navis needs Laravel Rust 0.4.
- `json(..)` of `#[navis::resource]` is gone: a list or a map fills its JSON column like any other
  field. Leave out `json(tags, parts)` and the `#[fill(skip)]` of the fields it named; the
  compiler says where.
- "Next" of a form in steps uses the framework's Precognition. Only the fields of the steps so far
  are checked, so a rule that asks the database about a later field doesn't run, and the rules an
  input struct's own `rules` adds are checked on "Next" too.

### Fixed

- "Next" in a profile form in steps doesn't send the "your email was changed" message.
- "Next" shows what is wrong with a whole row of a list, and with a word of a list of words, at
  that row or word, where it sent the whole form.

## [0.9.0] - 2026-12-16

### Added

- Plugins: a crate adds resources, pages, menu entries and translations to a panel with one line,
  `Panel::new().plugin(ActivityLog::new().keep(90))`. A plugin is a service provider that also
  implements `Plugin<U>`, so it has its own routes, jobs and settings too. Its resources and pages
  are marked `#[navis::resource(plugin)]` and `#[navis::page(plugin)]` and may be generic over the
  panel's type of user; one made for another type of user doesn't compile. A plugin that isn't
  added to the panel leaves nothing in it. An example crate is in `examples/activity`.
- `adjust` changes a resource from outside: a plugin by its own settings, the application what a
  plugin brings. `Panel::adjust::<Activities<User>>(|log| log.plural_label("Audit").allowed(audit))`
  sets its names, adds to its table and its form, and says who may do what. The application has the
  last word, whichever is written first. A column of another model doesn't compile, and changing a
  resource the panel doesn't have stops the start.
- Blocks and controls drawn by a plugin: `block::Template::new("navis-activity::timeline", data! {
  changes })` draws a template, and `.stylesheet(..)` and `.script(..)` name the files it needs,
  which load only where it shows. `Control::template(..)` edits a form's field with one. A plugin gives
  its templates and files in `extend`, `.templates(laravel::embed!("resources/views"))` and
  `.assets(laravel::embed!("public"))`, under its `NAME`, and an application overrides a template in
  `resources/views/vendor`. The page tells scripts of each part it swaps in with the event
  `navis:ready`. See "Templates" in `docs/plugins.md`.
- A plugin's page on the application's records: a page that takes an `AnyRecord` is added with
  `.record_page::<history>(Records::of::<Orders>().and::<Products>())`, or `Records::every()`, and
  is a tab of each record, for who may see the record. `AnyRecord` gives the record's resource,
  key, title and morph name, and `downcast::<Order>()` the record itself. The page's form and live
  blocks take it too.
- `navis:plugin "Activity log"` writes a plugin, a crate of its own with a page to begin with, and
  prints the lines that add it to the application. `docs/plugins.md` begins with how a plugin is
  made.
- `adjust` changes a resource's actions: `.adjust::<Orders>(|orders| orders.actions(|actions|
  actions.row(..).without_delete()))`.

### Fixed

- A long badge in the sidebar is cut with three dots instead of covering the entry's name, and a
  long name gives way to the badge.
- A record's page answers the status its policy names: `Access::deny_as_not_found()` gives a 404,
  as for a record that isn't there, where it gave a 403.
- The warning that `password_reset()` is on while the mailer is `log` reaches the log.
- The tab of a related list whose table is `without_count()` has no number, where it said 0.
- On a phone a card's title starts at the left when the first column is a number, and a selected
  card is tinted as one piece, not cell by cell.
- On a phone a dangerous button of a row or of a record's header folds to the end of the "⋯" menu,
  where Delete stood above the menu's own actions.
- "Save" of a page's own form, such as the profile, is translated into every built-in language.
- Searching or filtering a many-to-many's list answered 500 when the join table has a column named
  as one of the records' own, such as `title`.
- With `.languages([Language::Uk, Language::En])` an English reader gets the panel in English, where
  the built-in texts came in the first language. A text of the first language takes its own
  plural, not the reader's.
- Two forms on one page with a Markdown field of the same name: a form sent back with errors no
  longer puts its text into the other's field.
- A link in a table's cell shows a focus ring when a keyboard reaches it.
- A screen reader reads the error of a select, a longer text and a Markdown field with the field.
- In a browser that forbids storage the panel's script works, and only remembers nothing.
- Titles of records no longer stay as keys until a restart when the first visitor leaves while the
  panel learns them.
- Steps and the buttons on an uploaded picture are mirrored in right-to-left languages.

## [0.8.0] - 2026-12-16

### Added

- Tabs over a list: `.tab("Unpaid", Order::status.eq(OrderStatus::Placed))`, and `.tab_using("Mine",
  async |cx: PageContext<User>| ..)` for a condition that needs the user or the time. "All" comes
  first, unless the table is `.without_all_tab()`. Each tab says how many records it holds under the
  search and the filters set, all of them with one more query, and without numbers on a table
  `.without_count()`. The open tab is in the address (`?tab=unpaid`) beside the search, the filters,
  the sort and the page: a saved record, an action, the back button and the CSV keep to it. A tab
  never shows a record the resource's `fn query` keeps from the user. Related lists have their
  resource's tabs too; cards and a page's `RecordList` don't. See "Tabs" in `docs/tables.md`.
- What a table's columns come to, under them: `.footer_sum()` and `.footer_avg()` after a column of
  numbers, `.footer_range()` after one of numbers or dates, `.footer_count()` after any, which
  counts the filled ones and of a yes-or-no column the yeses. They are over every record the list
  finds under the tab, the search and the filters, not the page, and one query reads them all with
  the count. Related lists and a page's `RecordList` have them too. Who doesn't get the column gets
  no footer; one of text summed, or of an encrypted column, doesn't compile.
- Rows in groups: `.group_rows_by(Order::status)`, again for one more choice, and the toolbar has a
  menu of them with "Not grouped" first. It takes an enum, yes or no, text, a whole number, a date
  or a moment, or a belongs-to. A heading has the group's value, how many records it holds and its
  footers, and comes again on the next page when the group goes on there. Dates and moments are
  gathered by the day on the panel's clock, without totals. The choice is `?group=status`: a
  remembered list keeps it and the CSV has its order. See "What the columns come to" and "Groups of
  rows" in `docs/tables.md`.
- Filters that start set: `.default_value(OrderStatus::Placed)` after a filter of choices (again for
  more values), of yes and no or of text, and `.default_range(|today|
  today.saturating_sub(30.days())..=today)` after one of numbers or dates, worked out on each visit
  from the day on the panel's clock. Such a filter shows as any other that is set, and taken off it
  stays off: the plain table is then written `?page=1`. An address that says anything of the table
  is complete by itself. Related lists start with them too; cards, a page's `RecordList` and the
  panel's search don't. One after a filter of the other sort, or after a relation's filter, doesn't
  compile; a newtype over a number has a range with `impl navis::Ranged for Cents { type End = i64;
  }`.
- Lists that open as their user left them: `Table::remember(true)`, or `Panel::remember_lists(true)`
  for every list, a table's own word first. The tab, the search, the filters, the sort and the page
  size are kept in the user's session, for each resource, until they sign out; the list's plain
  address leads to the address of that state. What the table no longer has, or the user no longer
  gets, is left out. Off by default, and never with the `cookie` session driver, which the start
  says in the log. See "Filters that start set" and "Lists that open as they were left" in
  `docs/tables.md`.
- `.editable()` after a table's column: its value is changed in the table, without opening the form.
  A yes or no is a switch; an enum's value opens as a select, and text, a number and an amount of
  money as a box, on a click or on Enter at the cell's pencil. Enter and leaving the cell save,
  Escape puts the old value back, and the table comes again as it is shown, with the focus where it
  was. A cell is saved as the record's form would be with that one change: for who may update the
  record, through the same input struct with all its rules, the resource's `update` and the model's
  hooks. Only that column is written, so two people changing different cells of one record both keep
  their change. When a rule of another field is broken nothing is saved, and a notice names the
  field and leads to the form. A field the form doesn't send for this user or record is plain text.
  It works in related lists and in a `RecordList`; without the script the switches work and the rest
  is text. A column no cell could be saved from doesn't compile, or stops the start with the reason.
  See "Changing a value in the table" in `docs/tables.md`.
- Rows in an order users give them: `.reorderable_rows(Collection::position)` on a table. It opens
  sorted by that column of whole numbers, and each row has a grip to drag it by, with a mouse, a pen
  or a finger; from the keyboard and without the script buttons move a row up and down, past a
  page's end too. Rows move only while the list shows all of them in that order, and only a record
  its user may `update`. A related list of a has-many orders its own rows. The moved record is saved
  with its model's hooks and events; as few others as it takes make way, with one query that leaves
  their `updated_at`. Equal and empty positions are numbered with the first move. A column that
  isn't of whole numbers, or another model's, doesn't compile. See "The order of rows" in
  `docs/tables.md`.
- "All 340 matching" in the bar of the selected rows: a bulk action, "Detach" or an export for every
  record the list finds with its tab, search and filters, over all its pages, in related lists as
  well and without the script. The page sends the list's address and the number shown, not the keys:
  the server reads the records anew, in the user's scope, asks the policy for each, and the action's
  closure runs once with all of them. More records than were shown: the action asks again with the
  new number. An address that isn't the list's own, or names a filter or tab the table or this user
  no longer has, is a 422. Offered up to `bulk_limit` (1,000), past it the bar says so; not for a
  table `.without_count()`. See "The selected rows, and all that match" in `docs/actions.md`.
- `.export_csv()` also puts "Export" in that bar: the selected rows, or all that match, as CSV, in
  related lists too.
- `.allowed(|cx: &PageContext<User>| ..)` after a table's column and filter, a record page's detail
  and a form's field: who gets it. For anyone else it doesn't exist. A column has no cell, no entry
  in the column manager, no place in the CSV or on a record's page, and neither the search, a sort
  nor a filter, also one written into the address by hand, tells its values; nor does another
  resource's column that shows it (`.show(..)`) or adds it up (`.sum(..)`). A field isn't drawn, its
  picker and its actions are gone, and what is sent for it anyway is dropped: a new record is saved
  without it and a record keeps its own value, an `Option`'s too. A field that waits for it
  (`.visible_when(..)`) goes with it. The rule is asked once a request. Checked at start: the
  panel's type of user, and that a form can be saved without the field. See "Columns some users
  don't get" in `docs/tables.md` and "Fields some users don't get" in `docs/forms.md`.
- `.image()` on a column and on a record page's detail: the stored picture it names, small and of
  one size, loaded lazily, with the record's title as its text; of several, the first and "+N".
  `.round()` cuts it to a circle and `.disk(..)` names its disk, which is otherwise the form's file
  field's, else `public`. An empty value or a missing file shows a quiet tile. `kind::ImageKind`.
- `.swatch()`: a colour written as `#rgb` or `#rrggbb` as a dot of it, with the value where the
  pointer rests and for a screen reader; any other text stays text. `kind::SwatchKind`.
- `navis::FilePath`, the trait of a column that holds stored files' paths; a newtype opts in.
- A has-many written by its parent's form: `rows(lines)` in the attribute, with `pub lines:
  Vec<StoreLine>` in the input struct, where `StoreLine` fills the related model and has its key in
  `id: Option<i64>`. `rows(lines(key = uuid, position = OrderLine::position))` names another key
  field and the column that keeps the order of the rows. `.field(Order::lines).row(|line:
  RowForm<OrderLine, StoreLine>| ..)` says what a row shows: text, numbers, dates, times, a yes or
  no, an enum's value and a belongs-to. The records are created, changed and deleted in the parent's
  transaction. They are locked and read again first; only a record the form showed is deleted, a row
  nobody changed isn't written, and a request without the rows changes none. The related resource's
  policy is asked for each record that changes, and what is wrong is said at its row. Copies take
  the rows as new ones, and all of it works without the script. See "Records written in the parent's
  form" in `docs/relations.md`.
- A row of a has-many in the parent's form (`rows(..)`) has the form's own controls: a belongs-to of
  many records is searched for, or chosen on a page of its own without the script; amounts take
  `.money(..)` and `.money_minor(..)`; dates and times, a date with a time too, have the calendar. A
  search asks by the rights the row is saved by.
- A field can offer what fits another field's value. `.options_for(Order::customer, |addresses,
  customer: i64| addresses.filter(Address::customer_id.eq(customer)))` narrows the records a
  relation's field offers; `.choices_for(Product::category, |category: Category| category.sizes())`
  gives an enum's values, also in an action's form. While the other field is empty nothing is
  offered and the field says which to choose first; when it changes, the options change with it,
  down a chain of fields, and a value that no longer fits is cleared, which a screen reader hears. A
  save checks the value against the other field as it was sent, and a picker's search keeps to it.
  Without the script a button beside the field does the same. Checked at compile time: the closure
  takes the other field's own type. Checked at start: the other field comes first. A field that
  waits for one `.allowed(..)` keeps from a user is gone with it, and the record keeps both values.
  See "Options that fit another field" in `docs/forms.md`.
- A morph-to the resource lists in `relations(..)` is a column, `.column(Comment::commentable)`:
  what the record is and its title, "Order · HS-1042", leading to it, read through each kind's own
  resource with its scope and policy. A record out of sight, gone, or of a model without a resource
  is "Hidden", in a CSV download too. It is also a detail of the record's page and a column of a
  `RecordList`.
- `.filter(Comment::commentable)` picks kinds, `?commentable=product,order`, among those the user
  sees.
- A morph-many's list creates, its record filled in as the parent, and takes `.attachable()` and
  `.detachable()`.
- `navis::MorphKind<MorphType<E>>` (or of an `Option`) holds a morph-to's type column in an input
  struct, which the framework doesn't validate yet.
- A morph-to the resource lists is a field of its form, `.field(Comment::commentable)`: what the
  record is, then a picker of that kind's records, as one field. The kinds are those whose resource
  the user sees; another kind clears the record picked, as the same key is another record there. A
  save checks the kind and the record. Without the script "Show the options" and "Choose…" do the
  same.
- A record the user doesn't see is "Hidden" in the form too, with neither its kind nor its key, and
  stays as it is when the form is saved.
- `.attachable()` and `.detachable()` after a has-many's list, `relations.list(Customer::orders)
  .attachable().detachable()`: existing records are attached to the record and detached from it,
  with the same "Attach" panel and "Detach" buttons as a many-to-many's list, and without the script
  too. Both are off until asked for, as a record attached leaves the parent it had: the panel says
  which one and asks first. Each record is saved as its own form would be with that one change, for
  who may update both records: through the related resource's input struct, its `update` and the
  model's hooks, and only the column that ties it to its parent is written. Several go all or none;
  a notice names the record that stopped them and says why. A list that couldn't work this way, such
  as `.detachable()` where the column isn't an `Option`, stops the application at start with the
  reason. See "Attaching to a has-many" in `docs/relations.md`.
- `RecordList::without_footers()` leaves out what the table's columns come to under them, as for a
  list of the last five orders.
- An action the user may not run now shows disabled, with the reason, when its refusal gives one:
  `Access::deny("Paid orders can't be deleted")` from a policy, from an action's `allowed` or from a
  resource's own `allowed`, which now answer `bool` or `laravel::auth::Access`. On rows and in their
  menu, in a record's header, on selected rows, in a `RecordList`, on a form's field, on Edit,
  Delete, Create and Duplicate, and on a `Button::action` of a page or a notice. The reason shows
  where the button is pointed at, focused or pressed, is read by a screen reader, is translated, and
  works without the script. A plain refusal still hides the button.
- A request refused with a reason says it: in the script's notice, on the page of the 403, and in
  the notice of a bulk action that left records out.
- Console commands, listed under `navis`. `navis:resource Post` writes a resource with the input
  struct its table asks for: a field for each column, `Option` for one that may be NULL, and the
  rules the table sets (`required`, `max_length`, `one_of`, `exists`, unique values). A type without
  a field of its own is left as a comment. `--path` and `--table` say where and from what.
- `navis:page Reports` writes a page of blocks, and `navis:page --dashboard` the dashboard. Both
  commands write one new file, print the `mod` lines that add it, and never change a file that
  exists.
- `Panel::make_user(async |new: NewUser| create!(User { .. }).await)` says how a user of the panel
  is made and adds `navis:user`, which asks for a name, an email address and a password by the
  application's `PasswordRule`. It refuses a taken address and says when the user may not enter the
  panel. See `docs/commands.md`.
- `navis::testing`, helpers for an application's tests of its panel over HTTP, on the framework's
  own test client: `app.panel_as(&user)` (`PanelTesting`), then `.list::<Orders>()` with
  `.tab("Unpaid")` and `.filter(Order::status, [OrderStatus::Placed])`, `.create::<Orders>()` and
  `.edit::<Orders>(&order)` with `.fill(StoreOrder::note, "Call first")`,
  `.record::<Orders>(&order)`, `.visit::<reports>()`, `.run(REFUND, &order)` and `.run_on(ARCHIVE,
  [&one, &two])`. A form sends what it opens with but for the fields filled, an action that asks is
  answered "yes", and a field, column or record of another resource doesn't compile.
- Their assertions: `assert_shows`, `assert_missing` (by the records' keys in the rows),
  `assert_column_missing`, `assert_saved`, `assert_invalid`, `assert_notice`. Every answer is also
  the framework's `TestResponse`.
- The guide `docs/testing.md`.

### Changed

- A filter of a column or a relation named `tab` stops the application at start: the list's address
  keeps that name for itself.
- The address of a list keeps the name `group` for itself: a table's filter of a column named
  `group` stops the start.
- What a bulk action left out is said in one notice, after the action's own words: "328 done. 12
  left out: ..", with the policy's reasons, and how many records are gone. That notice is a warning
  and stays until it is closed. The two separate warnings are gone, and their texts from the
  translations.
- The rows of a table with `.export_csv()` have boxes for everyone who sees it, also where the user
  may run no bulk action, and in its related lists. A row whose box was off with a reason can now be
  selected; the action leaves it out and says why.
- A tab or a step of a form, and a tab of a record's page, with nothing to show in it isn't drawn.
  It used to show empty.
- The rows of a list in a JSON column have the calendar beside their dates and times.
- A morph-many's list shows "Create" when the related resource's input has both columns;
  `.without_create()` takes it away.
- A table or a record's page made from the model shows a listed morph-to in place of its two
  columns.
- An input with only one of a listed morph-to's two columns stops the application at start.
- A form whose input has a listed morph-to's two columns draws one field in place of two boxes,
  labelled by the relation, named or not. A form that names the type column stops the application at
  start: name the relation.
- A form opened from a morph-many's list shows its record as one text, "Order · HS-1042".
- **A policy that already denies with a message now shows its buttons, disabled, where they were
  hidden.** Answer `false` or `Access::deny_as_not_found()` to keep them out of sight. A row no bulk
  action takes for such a reason has its box disabled in place of none.
- `Button::action` shows as the action's own button does: it is left out where the user may not run
  the action on the record, or no longer sees the record. It used to show to everyone who saw the
  page.
- `Action::allowed` has a second type parameter, what its closure answers; only a call that names
  the first, `.allowed::<User>(..)`, has to change, to `.allowed::<User, _>(..)`.

### Fixed

- On a record's page a detail's own kind, such as `.badge()`, now wins over how the form's field
  shows the value (Markdown, long text, lists, files), as the guide says.
- The rows of a list in a form (`Vec` of a struct in a JSON column) stand under their headings
  again, and a select in a row shows its arrow.
- "Next" of a form in steps shows what is wrong in a list's rows under the field it is about.
- A form in tabs or steps opens on the one with a wrong row and counts its errors, as it does for
  other fields.
- A form for a copy of a record is still that copy's after a record was chosen on a page of its own,
  without the script.
- Searching in a picker of many records that may be left empty no longer puts the line that clears
  it first, so Enter picks what was found.
- A value in a row that couldn't be read is named by its field's label, not `lines.0.price_cents`.
- The arrow of a picker that searches sits at the end of its box.
- A column that sorts by an aggregate of a morph-many no longer adds up records of other kinds with
  the same key.
- "Create" of a related list whose form opens in a dialog opens it: the click fetched the form and
  showed nothing.
- Attaching and detaching from a record's own page come back to that page, not to its form.
- The form or the question of an action opened from a related list on its record's page keeps the
  list, so the handler gets the `Parent` it was run under. It got none on the second step, and an
  action that takes a `Parent` without an `Option` failed.
- Without the script, a row's open menu is no longer covered by the buttons of the rows under it.
- A form no longer takes the seconds off a time nobody changed. Its box goes to the minute, and
  saving a record, running a row action whose form starts from the record or saving a copy by
  `Action::replicate()` wrote `Timestamp`, `DateTime` and `Time` values back to the minute; a moment
  in the hour a clock set back shows twice could move by that hour. A time sent as the form shows it
  now stays as the record keeps it, to the microsecond, and the input struct's rules see that value.
  A time the user changes is saved as typed.
- A money field that can't be read says "must be a valid amount", not "must be an integer", and the
  bounds of its rules are said as amounts: "at least 1.00", not "at least 100" cents.
- `.since()` says "now" for a moment of the same second, not "in 0 seconds".
- The rows of a list on a record's page write dates and times in the language's format, not as
  `2026-12-31`, show a dash for an empty value, and on a phone name each value: their headings were
  an empty strip there.

## [0.7.0] - 2026-12-15

### Added

- Menu groups fold: `MenuGroup::collapsible()`, and `.collapsed()` to start folded. The browser
  remembers a group as the user left it, the group of the open page is always open, and a folded
  one shows a dot when an entry inside has a badge. Without the script they fold too.
- `const SORT: i32` on a resource: its place in its menu group.
- Entries under others, one level deep: `const UNDER: Option<MenuParent>` on a resource, with
  `MenuParent::resource::<Orders>()` or `MenuParent::page::<reports>()`, and `under = Orders` on
  `#[navis::page]`. They show while the parent or one of them is open. A parent that is out of
  the menu or itself under another doesn't compile.
- Links of your own: `Panel::menu([..])` in the menu and `Panel::user_menu([..])` above "Sign
  out", each a `MenuItem::link(label, url)` with `.icon(..)`, `.new_tab()` and `.allowed(..)`, and
  in the menu `.group(..)`, `.sort(..)` and `.badge_using(..)`, which an entry of the user menu
  doesn't take.
- `navis::url` builds the address of such a link before the panel starts.
- Charts: `block::Chart::line(..)`, `::bar(..)` and `::donut(heading, rows, |row| label)` draw
  your rows, `.series(label, |row| number)` says what of each. `.color(..)` follows a series,
  `.stacked()` is for bars, `.money(Currency::USD)` and `.numeric(2)` say how the numbers are
  written, in the reader's language. The same numbers are a table under the chart, which is what
  shows without the script. Chart.js draws them, and only a page with a chart loads it.
- `usize` is a number (`navis::Numerical`): a `.len()` in a chart's series.
- `block::Live::new(handler)`: a block of a page with an async handler of its own, which takes
  extractors as a page does. `.lazy()` fetches it when the user scrolls to it, `.refresh(Duration)`
  again at that pace while the tab is seen, and `.placeholder_height(..)` keeps room for a lazy
  one. A handler that fails leaves a message with "Try again" in the block's place, not an error
  page. A block the user doesn't get on the page can't be fetched either.
- `Block::from(vec![..])`: several blocks as one, under each other.
- Buttons in a notice: `Notice::actions([..])`, links and buttons that run an action. Such a
  notice stays until it is closed, unless it says `.closes_after(..)`.
- `Button::action(UNARCHIVE, &order)` runs a row action on a record, in a notice ("Undo") and on
  any page of blocks, through the action's own address, with its policy, `allowed`, question and
  form. `.label(..)` says something else than the action's own label. The action is named by a
  constant, `const UNARCHIVE: ActionName<Orders> = ActionName::new("unarchive")`, which
  `Action::new(..)` takes too. A record of another resource doesn't compile; a name the resource
  doesn't list stops the page in a debug build, and a release build draws no button and logs it.
- The dashboard is yours: `#[navis::page(dashboard)]` puts a page of blocks at the panel's own
  address, with its forms, live blocks and filters, as any page. Its `label` and `icon` name it in
  the menu; `url::page::<home>()` is its address. Without one the panel's greeting and shortcuts
  stay as they were. An `allowed`, which would lock out who signs in, doesn't compile.
- Filters of a page: `InputForm::new().filters(&chosen)`, in the place of `.run(handler)`, draws a
  `#[laravel::query]` struct as a form that sets the page's address, so a link and the back button
  keep what is chosen and live blocks read it as the same `Query<..>`. With the script a change
  applies at once and in place; without it there is an "Apply" button. "Reset" goes back to the
  struct's defaults, and a wrong value in the address is read as them.
- `block::Shortcuts::new()`: the panel's cards of the resources, with their counts, as a block.
- A search over the whole panel: a box in the top bar, also on Ctrl+K, Cmd+K and `/`, that lists
  what it finds as typing pauses, and the page of all results, `{panel}/_search`. Every resource
  in the menu whose table searches something takes part, by its own searched columns, scope and
  policy; resources and pages are found by name.
- `fn description(&Model) -> Option<String>` on a resource: the line under a record's title there.
  `const IN_SEARCH: bool = false` keeps a resource out.
- `Panel::search_using(async |term: SearchTerm, ..| Ok(vec![SearchResult::new(title, url)]))` adds
  results of your own, each with `.description(..)`, `.icon(..)` and `.group(..)`.
- Progress of queued work: `Notice::progress(batch)` follows a batch of the framework's queue. The
  notice stays, with a bar and "340 / 1,200", comes back on the next page and turns into the news
  of how the batch ended. `.then(text)` is the good news' title, and `.cancellable()` adds a "Stop"
  button that asks first. Only the user who began the batch may ask about it or stop it. It needs
  the tables of the framework's `queue::tables!()` migration and a running worker.
- `block::Progress::new(label, done, total)`: how much of something is done, as a bar, and
  `Progress::of(label, &batch)` for a batch. In a `Live` block that refreshes it moves by itself.
- `block::RecordList::<Orders>::new()`: a resource's records on any page of blocks, the dashboard
  and a `Live` block among them, drawn by the resource's own table with its columns, links and row
  actions, which come back to that page. `.query(|orders| ..)` narrows the records within the
  resource's own `fn query`, `.columns((Order::number, Order::customer))` picks the columns, and
  `.default_sort(..)` and `.per_page(..)` are as on the table. A user who may not see the resource
  gets nothing, nor a section that holds only the list.
- How a window looks: `Window::new()` with `.heading(..)`, `.description(..)`, `.icon(..)`,
  `.width(Width::Wide)` and `.sticky_footer()`, given to an action's form, a resource's form or a
  record with `.window(..)`. Its texts take the question's placeholders, such as `:title`, and a
  page of its own shows them too.
- `Action::open_in(Place::Drawer)`: an action's form in a drawer, or with `Place::Page` on a page
  with an address of its own, which the back button and a reload know.
- `Action::description(..)`: what running it does, under its question or its window's heading.

### Changed

- Notices pop up in the middle under the top bar, no longer in the top end corner, where one that
  stays covered the page's buttons and a table's filters; in a window narrower than 80rem they
  show at the foot. `.notice_position(NoticePosition::TopEnd)` brings the corner back.
- The entries of a menu group stand by one `sort`: a page with a negative one now comes before
  the group's resources, not only before its other pages. With every `sort` at `0` the order is
  as before.
- In the top bar a group's heading shows a dot when an entry inside has a badge.
- The `badge` of a resource with `IN_MENU = false` is no longer worked out, as nothing shows it.
- The panel's script is served at `/vendor/navis-script/navis.js`, not
  `/vendor/navis/js/navis.js`: a proxy or CDN rule that names `/vendor/navis/` needs both. The
  part for Markdown fields, `/vendor/navis/js/markdown.js`, is loaded only where a form has such
  a field.
- A row action comes back to whichever page of the panel it was run from, not only to the pages
  of its own resource. An address out of the panel still leads to the resource's table.
- A record's page and the forms go back to the page their address names in `back` when it is one of
  the application's own, or a resource's screen with blocks of the application's; before, only to
  the pages that list the resource's records.
- Every panel has a search box in its top bar; `Panel::without_search()` takes it away. In a narrow
  window it fills the room between the menu's button and the user menu.
- `Panel::debounce` is the pause of that box too.
- A form that only opens a page, sent while another has changes not saved, asks first in the
  browser's words, as reloading the page does.
- A notice that closes by itself waits while the keyboard is in it, as it does under the pointer.

### Fixed

- **A form no longer loses the value of an encrypted column.** The form of a record with a column
  of the type `Encrypted<String>` showed the ciphertext in its box, and saving it, even unchanged,
  encrypted that text once more: the application then read ciphertext where its value was. A copy
  made by `Action::replicate()` and a row action's form that starts with the record's values did
  the same. They now hold the plain value, and an unchanged save writes nothing.

  Check the records saved in the panel before this: a value encrypted twice, decrypted once, is a
  text that decrypts again. Loading the model decrypts it once, so for each such column:

  ```rust
  while let Ok(inner) = laravel::crypt::decrypt_string(&account.iban) {
      update!(account { iban: inner }).await?;
  }
  ```

  A column that holds such texts on purpose is the exception. Keep a backup of the table, and the
  keys in `APP_PREVIOUS_KEYS` until it is done.
- The back button keeps the menu's badges and the links of your own, which a table's earlier
  search, sort or page came back without.
- After an action run with the script the menu keeps its badges and the links of your own; they
  came back only with the next page.
- Notices show without the script, as callouts above the page with their links and buttons.
- A second click on an action's button while the page it goes on to was loading ran it again.
- An address with `..` in its path is not one of the panel's to go back to after signing in.
- In a narrow window the menu's drawer shows the names, headings and badges when the sidebar was
  folded to its icons in a wide one.
- The ciphertext of an encrypted column no longer shows anywhere: in a table's or a related
  record's column that names it, the copy button, the CSV, a record's page, and the title of a
  record whose `name`, `email` or the like is encrypted. The value shows as `••••••••` there, and
  such a record is titled by its next column or its key. A user who may not change a record gets
  its encrypted fields empty in a copy and in an action's form.
- A form no longer rounds a `Decimal` with more digits than a float keeps, about 17: it showed the
  rounded number, and an unchanged save stored it.
- Enter on a step of a form before the last opened the next one, and then neither Enter nor the
  form's button sent the form for ten seconds.
- The trend line of a `Stat` stands on its card's bottom edge when the card beside it is taller.
- A field that takes the focus in a dialog scrolls clear of the header and the buttons that stay.

### Removed

- Templates that nothing drew: `partials/widget`, `partials/widget-row`, `widgets/stats` and
  `widgets-page`, with their styles. An application with a copy of `page.html` of its own deletes
  the two lines that include `navis::partials.widget-row` from it.

## [0.6.1] - 2026-12-15

### Fixed

- Enter in a field sends the form. With a button of a field before "Create" or "Save changes" (a
  field's action, a picker's "+", a Markdown field's "Preview") it pressed that one instead, and
  a form with steps in a dialog closed with what was typed.
- A form's tab, and a field named in the list of what is wrong, open with changes not saved; they
  asked to leave the page first.

## [0.6.0] - 2026-12-15

### Added

- Long forms: `.tab(label)`, `.step(label)` and `.fieldset(legend)` on a resource's and an
  action's `Form` and on a page's `InputForm`; `.tab(..)` and `.fieldset(..)` on `RecordView`.
  Each starts at the field named next and runs to the next of its kind or a larger one (a step
  holds tabs, a tab sections, a section fieldsets); fields before the first stand above them.
  `.icon(..)` follows a tab or a step, `.description(..)` a step too, `.columns(..)` a fieldset.
  A part with nothing in it doesn't compile (`OnTab`, `OnStep`, `OnFieldset`; `StartsStep`,
  `StartsTab`, `StartsSection`, `StartsFieldset`, `TabCursor`, `TakesDescription`).
- Steps show one at a time with "Back" and "Next"; "Next" sends a Precognition request
  (`Precognition: true`, the fields so far in `Precognition-Validate-Only`) and the server checks
  those fields by the input struct's rules without saving, running a handler or storing a file.
  Typed values, passwords and chosen files stay. The form for a record and the record's page
  show steps as tabs.
- A form sent with errors opens on the first tab or step with one; each counts its errors; a
  folded section with an error opens; the tab sent back stays open (`_tab`).
- Form sections fold and sit aside: `.collapsible()`, `.collapsed()`, `.aside()`, as on a
  record's page.
- Without the script every tab and step shows, one after another under its heading, and the
  form is sent once.
- A forgotten password: `Panel::password_reset()` puts "Forgot your password?" on the sign-in
  page, with a page that mails a link and one that chooses a new password from it. The link
  works for 60 minutes and once, and signs out every device. The answer is the same, and takes
  as long, for every address; only users who may enter the panel get the mail. An address may
  ask twice a minute and try five new passwords a minute. With the `log` mailer the panel
  warns at start.
- A verified email address: `Panel::email_verification()` lets only users who have verified
  their address in; anyone else sees a page that mails a link (60 minutes) and offers another,
  up to six a minute. It compiles only for a user type that derives
  `laravel::auth::MustVerifyEmail` (`navis::VerifiesEmail`).
- The profile page, first in the user menu: the user's details, the password changed with the
  current one, and signing out every other device. `Panel::profile(|user| InputForm::new()..)`
  gives it the application's form of the details; a new email it saves is told to the old
  address. Five wrong current passwords a minute make the forms wait.
  `Panel::without_profile()` takes the page away.
- The panel's mail, queued in the language of the user who asked: `navis::auth::ResetLinkEmail`,
  `VerifyEmail` and `EmailChanged`, with the views `navis::mail.reset-link`, `verify-email` and
  `email-changed`. The icon alias `user-menu.profile`.
- The guide `docs/account.md`.
- Markdown fields show the text and its preview side by side ("Side by side", beside "Write"
  and "Preview"), on windows at least as wide as a laptop's and not in a dialog. The preview
  follows the text as typing pauses, one request at a time; past 50,000 characters it waits for
  two seconds. The reader's choice is kept in the browser (`nv-markdown-mode`).
- Without the script a markdown field has a "Preview" button that opens the text, as the panel
  draws it, on a page of its own in a new tab (`POST {panel}/markdown/page`).
- Choices laid out on the form, on a resource's and an action's `Form` and on a page's
  `InputForm`: `.radio()` shows an enum's values as radio buttons, `.buttons()` as a row of
  buttons with the chosen one pressed, and `.checkboxes()` ticks a list of them in boxes however
  many there are. An `Option` starts with "None". `.radio()` and `.buttons()` also lay out the
  choices of a field kind that draws `Control::select(..)`. They are the browser's own controls
  and work without the script. On a field of the wrong type they don't compile
  (`navis::value::Choosable`, `Tickable`).
- `.suggestions([..])` on a field of text: the browser offers them as the user types, and any
  other text may be typed.
- `.autofocus()`: the cursor starts in this field, on a page or in a dialog, unless the form came
  back with what is wrong. Two in one form stop the application at start.

### Changed

- `profile`, `forgot-password`, `reset-password` and `verify-email` are the panel's own
  addresses: a resource or a page of the application can't take them.
- A page form's password field named `current_password` asks the browser for the saved
  password (`autocomplete="current-password"`).
- The markdown preview is drawn at most 120 times a minute for each user.
- Markdown keeps an `<input>` only as a task list's disabled checkbox: any other one people
  type becomes such a box, with no name or value.
- A form draws its fields in the order it names them with `.field(..)`, not in the input
  struct's order, so a tab, a step, a section or a fieldset holds exactly the fields named after
  it. A field the form doesn't name still follows the field before it in the struct (or stays
  first). The same holds for a page's `InputForm`. Migration: a form that named fields out of the
  struct's order now shows them in the named order; reorder the `.field(..)` calls if the old
  order was wanted.

### Removed

What 0.5 deprecated is gone; each line names what replaces it.

| Removed | Use instead |
|---|---|
| `#[navis::page(group = "Sales")]`, a group in quotes | `#[navis::page(group = SALES)]`, with `pub const SALES: MenuGroup = MenuGroup::new("Sales");` |
| `Panel::density_switch(bool)` | `.without_density_switch()` for `false`; leave `true` out |
| `Panel::theme_switch(bool)` | `.without_theme_switch()` for `false`; leave `true` out |
| a table's `.paginated(bool)` | `.without_pages()` for `false`; leave `true` out |
| a table's `.row_url(..)` | `.row_link(..)` |
| a column's `.color(value, Color)` | `.color_for(value, Color)`, with a value of the column's own type |
| a column's `.description(..)` | `.helper(..)` |
| a to-many column's `.expandable(bool)` | `.without_expanding()` for `false`; leave `true` out |
| `.section_description(..)` on a `Form`, an `InputForm` and a `RecordView` | `.description(..)`, right after `.section(..)` |
| `Form::field_named("note")` and its value type `navis::form::cursor::Unchecked` | `.field(Restock::note)`, with `#[derive(navis::Fields)]` on the input struct |
| `Values::text_named("note")` | `.get(StoreProduct::note)`, with `#[derive(navis::Fields)]` on the input struct |
| `RecordView::labels(..)` | `.label_position(..)`, before the first detail |
| `Done::set(..)`, `.and_set(..)` | `Filled::set(..)`, `.and_set(..)` |
| `Done::invalid(..)`, `.and_invalid(..)` | `Filled::invalid(..)`, `.and_invalid(..)` |
| `Row::wrap(bool)` | `.without_wrap()` for `false`; leave `true` out |

### Fixed

- A field hidden by `.visible_when(..)` is hidden for the server too: a value sent for it anyway
  is dropped before the input struct reads it, in a resource's and an action's form, and its
  files aren't stored or removed. A hidden list that is an `Option` or a `Sometimes` is left out,
  as any other hidden field, instead of written empty.
- A record opened from a related list keeps the list's limits (`.without_delete()`,
  `.read_only()`) on the pages the application wrote for it: their tabs, header and forms name
  the list, so Edit and Delete don't come back there.
- A page's form (`InputForm`), the profile's too, asks before its unsaved changes are left, as
  the panel's `.warn_unsaved(..)` says.
- A link made from a record's value (a column's, a detail's, a row's, a block's or a notice's
  `.link(..)`, `.row_link(..)` and `Button::link`) leads only to an address without a scheme, or
  one of `http`, `https`, `mailto` or `tel`; with any other, such as `javascript:`, the value
  shows without a link.
- A money field reads `1,234` as a thousand and more where the language's decimals follow a
  point, and `1.234` where they follow a comma; it was refused as having too many decimals.
- A `back` with a line break or a letter a browser writes encoded no longer answers a save or an
  action with a server error: it leads to the plain table.
- A record's edit page goes back to the table its address names in `?back=`, as the form for a new
  record does.
- A form in a dialog opened from a related list names the list in its own page's address, so
  signing in again or deleting from it keeps the list's limits.
- A field that picks several records takes at most 10,000, a filter at most 200 values from the
  address, and a page of a picker's records far past the last one is empty: none of them is an
  error of the database.
- `ViewStyle::DisabledForm` on a resource without a form stops the application at start, naming
  it; it was ignored.
- A resource's `table` runs once at start, not twice.
- A wrong address of a logo, a favicon, a font or a stylesheet says at start whose it is, and an
  empty one that it is empty.
- A field's action run in the form for a new record opened from a related list draws the form
  again still tied to that list; the record saved after it could miss the list.
- A field's action keeps what else the form is for: a copy stays the copy of its record, and a
  form opened from a picker still picks the record once saved.
- A form that goes to the record's page or its edit form once saved (`AfterSave::View`,
  `AfterSave::Edit`) opens it in the related list it was opened from, so the list's
  `.without_delete()` and `.read_only()` hold there.
- A field that waits by `.visible_when(..)` for a field that waits for another is drawn hidden
  while any of them is, on the form and on the record's page, as the server reads it, whatever
  their order in the form.

## [0.5.2] - 2026-12-14

### Added

- Field kinds: `navis::kind::FieldKind<T>`, how a form edits a field. A kind says the control
  the field is edited with (`Control`: text, number, textarea, checkbox, select, date, time,
  date and time, password, or one of the browser's own boxes by `InputType`: colour, email,
  URL, phone, slider; with `.prefix(..)`, `.suffix(..)`, `.step(..)`, `.range(..)`,
  `.decimal_keys()`), what the control starts with from the record (`fill`), and how what was
  sent is read before the input struct reads it (`read`, answering with `Sent::value(..)`,
  `Sent::left_out()` or `Sent::invalid(message)`, which shows the message under the field and
  saves nothing). `FieldContext` has the field's name, the reader's language and the panel's
  clock. A field takes one with `.field(Product::stock).kind(StockCount)`, on a resource's or
  an action's `Form` and on a page's `InputForm`; a plugin adds its own option on
  `Form<M, C: FieldCursor>` and `InputForm<I, C: FieldCursor>`. A kind for another type than
  the field's doesn't compile.
- The panel's own fields are kinds: `TextareaKind` (`.textarea()`), `MarkdownKind`
  (`.markdown()`), `PasswordKind`, and `MoneyKind` and `MinorMoneyKind` (`.money(..)`,
  `.money_minor(..)`), the values a column and a filter of money take. A field of text, a
  number, a date, a time or a yes or no takes the kind of its type unless it names one.
- The example plugin `navis-stock-level` has a field kind, `.stock_count()`, which the demo's
  product form uses.

### Changed

- A page's form (`InputForm`) reads its fields as a resource's form does: a moment in time
  (`Timestamp`) is read on the panel's clock, as the browser's control writes it, and the form
  comes back with what was typed in it.
- `.kind(..)` on a field that is a file, a list or a map stops the application at start, naming
  the field: the form draws those in its own way.

No public item is renamed or removed in this version; there is nothing to migrate.

## [0.5.1] - 2026-12-14

### Added

- Filter kinds: `navis::kind::FilterKind<T>`, what a table's filter asks for. A kind reads what
  the filter is set to from the list's address, writes it back, gives the condition the list adds
  to its one query, and says which form (`FilterControl`: choices, yes or no, a range, a text)
  and which chip the panel draws; `FilterContext` writes values as the panel does. A filter
  takes one with `.filter(Product::stock).kind(LowStock { low: 5 })`, and a plugin adds its own
  option on `Table<M, C: FilterCursor>` (`navis::table::FilterCursor`). A kind for another type
  than the column's doesn't compile. The panel's own filters are kinds too: `ChoiceFilter`,
  `YesNoFilter`, `DateRangeFilter`, `NumberRangeFilter`, `TextFilter`, and `MoneyKind` and
  `MinorMoneyKind` for a filter whose column shows money. The example plugin
  `navis-stock-level` has a filter, `.low_stock(5)`, which the demo uses on its products.
- `url::replicate::<R>(&record)`, the address of the form for a new record of `R` filled from
  the record, with `.except(..)` (`/admin/posts/create?replicate=7&except=slug`). It opens for
  any resource that creates records, where the policy allows creating one and viewing this one;
  a resource no longer needs to list `Action::replicate()` for it.
- `Permission::Replicate`: an action allowed as a copy is, by the policy's `create` and `view`.
- A row action's `.link(|record| address)`: a click leads to an address of its record, where
  the action is allowed.

### Fixed

- A page's form without a handler doesn't compile: `Page::add(InputForm::new().field(..))`
  without `.run(..)` drew a form that accepted nothing and answered 405. The error says the form
  needs `.run(save)`.
- A page's form runs one handler: a second `.run(..)` on an `InputForm` doesn't compile, as on an
  action (it replaced the first handler before).

### Changed

- `.kind(..)` on a table takes a column's kind or, after a filter, a filter's: its bound is now
  `C: ValueCursor, K: KindOf<C::Value, C::Item>` (`ColumnCursor`'s `Value` moved to
  `ValueCursor`, its supertrait). Code that names `C: ColumnCursor<Value = T>` compiles as before.
- `Action::replicate()` leaves its columns out through the address (`except=`), so the form
  for a copy reads them from there.
- `InputForm<T, C, R>` knows, as a type, whether it has its handler: `InputForm::new()` gives
  `InputForm<T, NoItem, NotRun>` (`navis::block::NotRun`) and `.run(..)` an `InputForm<T, C>`,
  which a page takes. Migration: give every form on a page its `.run(..)`; a function of your
  own that returns a form without one writes `-> InputForm<Message, impl Complete, NotRun>`.

## [0.5.0] - 2026-12-13

### Added

- **Value traits**, in `navis::value` and at the crate's root: `Numerical` (whole numbers,
  `f32`, `f64`, `Decimal`), `WholeNumber`, `Dated` (`Timestamp`, `ZonedDateTime`, `Date`,
  `DateTime`), `Timed` (`Timestamp`, `ZonedDateTime`, `DateTime`, `Time`), `Textual` (`String`),
  `Uploaded` (`UploadedFile`, `Vec<UploadedFile>`), `Holds<V>` (a value of `V`, or `Option<V>`; a `&str` for text),
  each also for an `Option` of its types. An option that only
  makes sense for one kind of value asks for its trait, so on another type it doesn't compile,
  with a message that says what fits. A newtype opts in with one line:
  `impl navis::WholeNumber for Cents {}`.
- **A table knows, as a type, the item its chain is on** (`Table<M, C>`, `navis::table::cursor`):
  a column's option exists only right after a column, and an option about a kind of value only
  on a column of that kind; a filter's option only right after a filter that takes it. Mistakes that compiled and quietly changed the wrong column or did
  nothing are compile errors that say what fits. Zero cost: the state is a zero-sized marker,
  and the table is still built once, at start.
- `.color_for(value, Color)` and `.icon_for(value, Icon)` take a value of the column's own type,
  or of the type inside its `Option`; a text column takes a `&str`.
- `.helper(|row| ..)`, the line under a value; it, `.tooltip(..)` and `.link(..)` may return
  `None` (any `impl Into<Option<String>>`) for a row that has none.
- `.row_link(|row| ..)`, where a click on a row leads, `None` for a row that leads where it would
  without it.
- A record page's `.tooltip(..)` and `.link(..)` may return `None` too, as the table's do; an
  empty text shows no tooltip and no link there as well.
- `.searchable()` on a column the search can't look in, a date, a time, a yes or no or a number
  with a fraction, stops the application at start and says to filter by it instead; before, it
  did nothing.
- **A form knows, as a type, the item its chain is on** (`Form<M, C>`, `navis::form::cursor`):
  a field's option exists only right after a field, an option about a kind of value only on a
  field of that kind (`.textarea()` and `.markdown()` text, `.money(..)` numbers or text,
  `.money_minor(..)` whole numbers, `.accept(..)`, `.disk(..)` and `.directory(..)` a file), a
  picker's options only after a relation's field, and a section's only right after the section.
  A section with no field, at the form's end or before another, doesn't compile.
- `.field(StoreProduct::photo)`: a resource's form, and an action's, names a field of its input
  struct, with `#[derive(navis::Fields)]` on the struct; a field of another struct stops the
  application at start, naming both.
- `.options(|customers| ..)` and `.record_title(|customer| ..)` take the model the relation leads
  to, so the closure needs no type written.
- `.description(..)`, the line under a section's heading, right after `.section(..)`.
- `Monetary`, the value trait of what a money field holds: every `Numerical` type and `String`.
- **An action's form is typed by its input struct** (`Form<M, C, I>`, `I` the action's input):
  `.form(|form| form.field(Restock::note).helper(..))`, with `#[derive(navis::Fields)]` on
  `Restock`. It names only that struct's fields, takes the options of their types, and what only
  a resource's form has doesn't compile on it, with a message that says so.
- `Values::get(..)` reads a field a field's action is given as its type:
  `form.get(Product::category)` is an `Option<Category>`, `None` while the field is empty or holds
  what isn't one; `form.get(StoreProduct::note)` reads a field of the input struct.
- **A page's form knows the item its chain is on** (`InputForm<T, C>`), as a resource's form
  does: a field's option follows its field, `.textarea()` only a field of text, `.description(..)`
  right after `.section(..)`, `.columns(..)` before the first field or right after
  `.section(..)` (a section's columns, new on page forms), and a section with no field doesn't
  compile.
- `.visible_when(..)` names the other field as `.field(..)` does: a field of the input struct
  too, and on an action's form a field of its input struct.
- `#[derive(navis::Fields)]` names each field as serde reads it: after `#[serde(rename = "..")]`
  and the struct's `#[serde(rename_all = "..")]`; a field serde skips has no name.
- **A record's page knows, as a type, the item its chain is on** (`RecordView<M, C>`,
  `navis::record_view::cursor`), as a form does: a detail's option exists only right after a
  detail, `.tooltip(..)`, `.link(..)`, `.new_tab()`, `.copyable()` and `.icon(..)` only after a
  detail of one value (a column or a belongs-to, not a many-to-many's chips), a section's options
  only right after `.section(..)`, and a section with no detail doesn't compile.
- `.label_position(..)` before the first detail sets where every label of the page sits, as
  `.columns(..)` and `.empty(..)` do there; right after a detail it is that value's.
- **A record's cards and related lists know, as a type, the item their chain is on**
  (`Relations<M, C>`, `navis::relations::cursor`), as a table does: a list's option exists only
  right after `.list(..)`, `.without_attach()`, `.without_detach()` and `.join_toggle(..)` only
  after a many-to-many's list, and a card takes only `.without_edit()` and `.read_only()`.
  `.join_toggle(..)` takes a column of the relation's own join row only, and `.card(..)` only a
  relation whose method returns a query of one model.
- `.span(..)` takes a `Span` wherever it is offered, on a form's field, a page form's field, a
  record's detail and a block: `.span(Columns::Two)` as before, or `.span(Span::Full)` for the
  whole row, as `.wide()` says it.
- **An action's kind is part of its type**, decided by its run: `.run(..)` makes a row action,
  `.run_many(..)` a bulk action and `.run_form(..)` a field's action (`navis::action::kind`).
  `.row(..)` takes only a row action, `.bulk(..)` only a bulk one and a field's
  `.suffix_action(..)`/`.prefix_action(..)` only a field's; an action given no run doesn't
  compile in any of them. `.on_record()` and `.shown(..)` exist only on a row action, before or
  after its run, and `.policy_for_new(..)` only on a field's action. A function that makes an
  action returns `impl RowAction<Product>`, `impl BulkAction<..>` or `impl FieldAction<..>`.
- `Filled`, what a field's action answers: `Filled::set(..)`, `.and_set(..)`,
  `Filled::invalid(..)`, `.and_invalid(..)`, `Filled::notice(..)`, `.and_notice(..)`. A `Done`
  converts into it, so a field's action may still answer with `Done::notice(..)` or
  `Done::redirect(..)`.
- **A handler's arguments are extracted where it runs** (`navis::state`): a page, a record's page,
  a page form's handler, a resource's `create`, `store`, `edit`, `update` and `destroy`, and a
  row, bulk or field's action each extract in a state of their own, so a context that doesn't fit
  there is a compile error that says which fits: `RecordContext` only where there is one record
  of its model. The framework's extractors work everywhere as before; a plugin's extractor may be
  written for some states only (`impl<M> FromRequestParts<InRowAction<M>> for Stamp`). Zero
  cost: a state is a zero-sized marker.
- A context, an action's `allowed`, `policy` or `policy_for_new`, and a resource's handlers,
  `allowed` and `fn query` written for another type of user than the panel's stop the
  application at start, naming the handler and both types.
- **`Parent<P>`**: a handler opened from a related list takes the list's record,
  `customer: Parent<Customer>`, or `Option<Parent<Customer>>` when it is opened from elsewhere
  too. A resource's `create`, `store`, `edit`, `update` and `destroy` and an action's closure
  take it; a page, `allowed` and `fn query` don't compile with it. It is read only for a handler
  that takes it, once, through the parent's resource, its `fn query` and its policy, with the
  handler's own records checked to be in that list: a `via` that names a record the user can't
  see, a list it doesn't have or a record outside it is a 404, one the policy keeps from them a
  403. `parent.lists(Customer::orders)` says whether the list is that relation's, the word `.list(..)` names it with. A parent no resource's
  list can give stops the application at start.
- **`Original<M>`**: a resource's `create` and `store` take the record a copy starts from
  (`Option<Original<Post>>`) when the form was opened by `Action::replicate()`, read again on
  saving through the resource's `fn query` and the replicate action's permission. Without
  `Action::replicate()` taking it stops the application at start.
- `cx.operation()` on a `RecordContext`: what the request does to the record, as the policy
  names it: `View` on a record's page and its form, `Update` in `edit`, `update` and a row
  action, `Delete` in `destroy` and a row action with `.permission(Permission::Delete)`.
- **One shape for `allowed`**: every `allowed` takes the context of where it is asked, by
  reference. A page's `fn(cx: &PageContext<User>) -> bool`, a record page's
  `fn(cx: &RecordContext<User, Order>) -> bool`, an action's
  `.allowed(|cx: &RecordContext<User, Product>| ..)` (with `cx.operation()`: `Delete` for an
  action allowed as deleting is, `Update` otherwise) and a resource's
  `async fn allowed(cx: &PageContext<User>, operation: Operation<'_, Post>)`.
- **A screen's blocks are handlers** (`navis::state::InListScreen`, `InCreateScreen`,
  `InEditScreen`, `InRecordScreen`): `.above_using(..)` and the other places' `*_using` take a
  closure of any extractors, as a page does, or of none: `async |cx: PageContext<User>| ..`,
  `async |cx: RecordContext<User, Order>, stats: Inject<Stats>| ..`, `async || ..`. The edit page
  and a record's page give `RecordContext` of the resource's model; on the list and the create
  page, or of another model, it doesn't compile. Their contexts' type of user is checked at
  start, as a handler's is.
- **A resource's badge takes the page's context**, as a page's badge does:
  `async fn badge(cx: PageContext<User>) -> navis::Result<Option<Badge>>` in its `impl`, taken out
  of the trait's `impl` by `#[navis::resource]` as `allowed` is, its type of user checked at start.
- The rows of a related list, the record's pages and forms they open, and the list's row and
  bulk actions name the list they come from (`?via=customers/5/orders`, `_via`), whatever it
  takes away; before, only a list that took editing or deleting away did, and the actions of a
  list drawn under its record's form named it to none.
- **Addresses are checked as the code compiles.** `#[navis::resource]` checks a resource's
  `SLUG`, and `#[navis::page]` a page's `slug`, given or made from the name: lower-case letters,
  digits, `-` and `_`, beginning and ending with a letter or a digit, and none of the panel's own
  addresses (`login`, `columns`, `pick`, `related` and the like; under a resource `create`,
  `edit`, `export`, `actions`, `bulk` and `fields`). The error points at the address and says
  what to change. Two resources or pages with one address still stop the application at start.
- **`MenuGroup`**: a group of the menu is a constant, defined once with its heading, icon and
  place, `pub const SALES: MenuGroup = MenuGroup::new("Sales").icon(Icon::Wallet).sort(1);`, and
  named by its resources, `const GROUP: Option<MenuGroup> = Some(SALES);`, and pages,
  `#[navis::page(group = SALES)]`, so a misspelt group doesn't compile. Groups go by their
  `sort`, then in the order they first appear; the icon shows beside the heading. Two groups with
  one heading but another icon or `sort` stop the application at start, naming who uses each.
- **One shape for a switch.** An option that switches something on takes no argument
  (`.compact()`, `.disabled()`, `.new_tab()`), what the panel gives by default goes with
  `without_*()` (`Panel::without_density_switch()`, `without_theme_switch()`, a table's
  `without_pages()`, a to-many column's `without_expanding()`, a row's `without_wrap()`), and only
  a setting the panel, a form or table, and a field share takes a `bool`
  (`.warn_unsaved(false)`). An option that depends on data goes through **`.when(condition, ..)`**,
  or **`.when_some(value, ..)`** for a value that may be missing, as the query builder's: every
  block, `Step`, `Page`, `Table`, `Form`, `InputForm`, `RecordView`, `Relations`, `Action`,
  `Actions`, `Notice`, `Screens`, `Places`, `Theme` and `Panel` take them:
  `Button::new("Ship").when(!order.can_ship(), Button::disabled)`.
- `Rgb::hex("#16a34a")` is a `const fn`: a colour kept in a `const` is checked as the code
  compiles.
- `Panel::without_login_limit()`, for a panel whose sign-in is limited elsewhere, such as by a
  proxy.
- `Badge::new(..)` and `Text::new(..)` take any value that displays, `Badge::new(product.stock)`,
  as `Stat::new(..)` does.
- `chip_values(0)` only counts a filter's values: "Author +5".
- **Addresses from types**, in `navis::url`: `list::<Orders>()`, `create::<Orders>()`,
  `record::<Orders>(&order)` (the record's own page, or its form for a resource without one),
  `edit::<Orders>(&order)`, `page::<reports>()` for a page of the panel or of a resource, and
  `record_page::<packing>(&order)` for a page of one record. A renamed resource or page, a page
  of one record without its record, or a record of another model doesn't compile, and the
  panel's path goes in front by itself. Each gives a `PanelAddress`, which every `link(..)` and
  `Done::redirect(..)` takes as a `String`. For that `#[navis::page]` also gives the page's name
  to a type, beside the function.
- **Kinds, public** (`navis::kind`): `ColumnKind<T>` says how a table's column, a record page's
  detail and a related card show a value of `T`, and `.kind(..)` names one after a column or a
  detail. The built-in options are short for the built-in kinds (`.money(..)` for `MoneyKind`,
  `.money_minor(..)` for `MinorMoneyKind`, `.numeric(..)` for `NumberKind`, `.date()`,
  `.date_time()`, `.time()`, `.since()`, `.badge()`), so a plugin's kind works exactly as they do:
  on a column of a type it doesn't show it doesn't compile. A kind gives back `CellContent`
  (text, a badge, an icon or a block) from a `CellValue`, written in the reader's language by
  `CellContext`. Guide: `docs/plugins.md`; an example plugin crate in `examples/stock-level`.
- A record page's details take the table's value-typed options: `.money(..)`, `.money_minor(..)`,
  `.numeric(..)`, `.date()`, `.date_time()`, `.time()`, `.with_seconds()`, `.since()`, `.badge()`
  and `.kind(..)`, each only on a value of its type, and only after a detail of one value.
- One renderer draws a cell in a table's row, on a record's page and on a related card, so the
  three no longer differ: a card's value shows its copy button and a column's "+N" list, and a
  record page's badge or icon takes the column's link and tooltip.

### Changed

What to change when upgrading from 0.4:

| 0.4 | 0.5 | |
|---|---|---|
| `fn table(t: Table<Product>) -> Table<Product>` in a resource | unchanged: `#[navis::resource]` writes the state the chain ends on | — |
| a function of your own `fn x(t: Table<Order>) -> Table<Order>` | `fn x<C: navis::Cursor>(t: Table<Order, C>) -> Table<Order, impl navis::Complete>` | breaking |
| an option after `.filter(..)`, a table's setting or `.group(..)`, or before any column | compile error: put it right after its column | breaking (it changed the column before, or stopped the application) |
| `.money(..)`, `.numeric(..)` on a column that isn't a number; `.money_minor(..)` on one that isn't a whole number; `.date()`, `.since()` on one that isn't a date; `.time()`, `.with_seconds()` on one without a time of day; `.date_time()` without both; `.limit(..)`, `.wrap(..)` on one that isn't text | compile error | breaking (it was ignored) |
| `.sortable()` or `.searchable()` after `.computed(..)` | compile error | breaking (it stopped the application at start) |
| `.searchable()` after `.count()`, `.sum(..)` or another aggregate | compile error | breaking (it was ignored) |
| `.searchable()` on a date, time, yes-or-no or fraction column | stops the application at start | breaking (it was ignored); filter by it instead |
| `.show(..)` after a column that isn't a belongs-to's, or of another model than the relation's | compile error | breaking (it stopped the application, or was ignored on a many-to-many) |
| `.count()`, `.exists()`, `.at_most(..)`, `.expandable(..)` after a column that isn't a relation's; `.sum(..)`, `.max(..)`, `.min(..)`, `.avg(..)` of another model's column | compile error | breaking (it stopped the application at start) |
| `.debounce(..)` after anything but a filter of text or `.at_least()`: a filter of values to tick, a range, a relation's records, a column or a setting | compile error: it follows a filter with a box to type in | breaking (it was ignored, or set the pause of a filter named earlier) |
| `.presence()`, `.records()`, `.at_least()` after anything but a relation's filter, or after `.at_least()` | compile error | breaking (it stopped the application at start or changed a filter named earlier; after `.at_least()` the last one won) |
| `.color(value, Color)` | `.color_for(value, Color)` | deprecated; the value has the column's type |
| `.icon_for("draft", Icon)` on an enum column, or a value of another enum | `.icon_for(Status::Draft, Icon)` | breaking: a text no longer compiles there (a misspelt one never matched) |
| `.description(\|row\| ..)` | `.helper(\|row\| ..)` | deprecated |
| `.row_url(\|row\| ..)` | `.row_link(\|row\| ..)` | deprecated; an empty text no longer counts as a link |
| `.row_actions(..)`, `.row_action_content(..)` in a `const` | call them where the table is built | breaking (no longer `const fn`) |
| `fn form(f: Form<Product>) -> Form<Product>` in a resource | unchanged: `#[navis::resource]` writes the state the chain ends on | — |
| a function of your own `fn x(f: Form<Order>) -> Form<Order>` | `fn x<C: navis::Cursor>(f: Form<Order, C>) -> Form<Order, impl navis::Complete>` | breaking |
| a field's option before any field, right after `.section(..)` or `.block(..)`, or after a form's setting | compile error: put it right after its field | breaking (it stopped the application, or changed the field named earlier) |
| `.section(..)` at the form's end or right before another `.section(..)` | compile error: give the section a field, or leave it out | breaking (it stopped the application at start, or dropped the first section) |
| `.columns(..)` after a field | compile error: before the first field, or right after `.section(..)`; a field takes `.span(..)` | breaking (it stopped the application at start) |
| `.section_description(..)` on a form | `.description(..)`, right after `.section(..)` | deprecated; elsewhere a compile error (it stopped the application at start) |
| `.textarea()` on a field that isn't text | compile error | breaking (it drew a box of lines for a number) |
| `.markdown()` on a field that isn't text; `.money(..)` on one that holds neither a number nor text; `.money_minor(..)` on one that isn't a whole number | compile error by the model's column; the input struct's field is still checked at start | breaking (it stopped the application at start) |
| `.field(Product::photo).accept(..)`, `.disk(..)`, `.directory(..)` by the model's column | `.field(StoreProduct::photo).accept(..)` with `#[derive(navis::Fields)]` on the input struct | breaking: the model's column holds a path, so a file's options don't compile on it |
| `.options(..)`, `.record_title(..)` after a field that isn't a relation's, including the key column `Order::customer_id`, or for another model | compile error: name the relation, `.field(Order::customer)` | breaking (it stopped the application at start) |
| `.creatable(..)`, `.editable(..)` after a field that isn't a belongs-to's | compile error | breaking (it stopped the application at start) |
| `Form::after_create`, `after_update`, `without_create_another` in a `const` | call them where the form is built | breaking (no longer `const fn`) |
| `navis::form::ByRelation` | removed: `.field(..)` tells a relation by its type | breaking (it was never written) |
| `form.field_named("note")` | `form.field(Restock::note)` with `#[derive(navis::Fields)]` on the input struct | deprecated |
| `values.text_named("note")` in a field's action | `values.get(StoreProduct::note)` with `#[derive(navis::Fields)]` on the input struct | deprecated |
| on an action's form, `.field(Product::stock)` (a column of the model), a relation, or a field of another input struct | compile error: name a field of the action's input struct, `.field(Restock::quantity)` | breaking (a column worked only when the input struct had a field of its name; a relation or another struct's field stopped the application at start) |
| on an action's form, `.open_in(..)`, `.create_in(..)`, `.edit_in(..)`, `.after_create(..)`, `.after_update(..)`, `.without_create_another()`, `.creatable_pickers(..)`, `.editable_pickers(..)`, `.block(..)`, `.disabled()`, `.disabled_on_edit()`, `.only_on_create()`, `.only_on_edit()`, `.suffix_action(..)`, `.prefix_action(..)` | compile error | breaking (it stopped the application at start) |
| `FieldOf<M, K>` in a bound of your own | `FieldOf<M, I, K>`: `I` is what the form saves through, `navis::form::ResourceInputs` for a resource's | breaking |
| on a page's form, a field's option before any field, right after `.section(..)`, or after `.run(..)`, `.fill(..)`, `.submit_label(..)` | compile error: put it right after its field | breaking (it panicked when the page was drawn, or changed the field named earlier) |
| on a page's form, `.section(..)` at the end or right before another `.section(..)`; `.textarea()` on a field that isn't text | compile error | breaking (it stopped when the form was put on the page, or drew a box of lines for a number) |
| on a page's form, `.columns(..)` after a field, or after a setting that follows one | compile error: before the first field for the form's, right after `.section(..)` for the section's | breaking (it set the form's columns) |
| a page form's `.section_description(..)` | `.description(..)`, right after `.section(..)` | deprecated; elsewhere a compile error (it panicked when the page was drawn) |
| a function of your own `fn x() -> InputForm<Message>` | `fn x() -> InputForm<Message, impl navis::Complete>` | breaking |
| `fn view(v: RecordView<Order>) -> RecordView<Order>` in a resource | unchanged: `#[navis::resource]` writes the state the chain ends on | — |
| a function of your own `fn x(v: RecordView<Order>) -> RecordView<Order>` | `fn x<C: navis::Cursor>(v: RecordView<Order, C>) -> RecordView<Order, impl navis::Complete>` | breaking |
| on a record's page, a detail's option before any detail, right after `.section(..)`, or after `.open_in(..)` or `.style(..)` | compile error: put it right after its detail | breaking (it stopped the application at start, or changed the detail named earlier) |
| `.tooltip(..)`, `.link(..)`, `.new_tab()`, `.copyable()`, `.icon(..)` after a many-to-many's detail | compile error | breaking (it was ignored) |
| on a record's page, `.section(..)` at the end or right before another `.section(..)` | compile error: give the section a detail, or leave it out | breaking (the section was dropped) |
| `.collapsible()`, `.collapsed()`, `.aside()` anywhere but right after `.section(..)` | compile error | breaking (it stopped the application at start) |
| on a record's page, `.columns(..)` after a detail | compile error: before the first detail, or right after `.section(..)`; a detail takes `.span(..)` | breaking (it stopped the application at start) |
| on a record's page, `.empty(..)` or `.label_position(..)` right after `.section(..)` or after a page's setting | compile error | breaking (`.empty(..)` changed the detail named earlier) |
| a record page's `.section_description(..)` | `.description(..)`, right after `.section(..)` | deprecated; elsewhere a compile error (it stopped the application at start) |
| `RecordView::labels(..)` | `.label_position(..)` before the first detail | deprecated |
| `.detail(StoreOrder::number)`, a field of an input struct | compile error: name the model's column, `.detail(Order::number)` | breaking (it stopped the application at start) |
| `RecordView::open_in(..)`, `style(..)` in a `const` | call them where the page is built | breaking (no longer `const fn`) |
| `fn relations(r: Relations<Order>) -> Relations<Order>` in a resource | unchanged: `#[navis::resource]` writes the state the chain ends on | — |
| a function of your own `fn x(r: Relations<Order>) -> Relations<Order>` | `fn x<C: navis::Cursor>(r: Relations<Order, C>) -> Relations<Order, impl navis::Complete>` | breaking |
| `.without_create()`, `.without_delete()` after `.card(..)` | compile error: a card takes `.without_edit()` or `.read_only()` | breaking (it was ignored, or changed the list named before the card) |
| a list's option before any `.list(..)` or after `.layout(..)` | compile error: put it right after its list | breaking (it stopped the application at start, or changed the list named earlier) |
| `.without_attach()`, `.without_detach()`, `.join_toggle(..)` after a list that isn't a many-to-many's | compile error | breaking (it stopped the application at start) |
| `.join_toggle(..)` with a column of another join row than the relation declares | compile error | breaking (it stopped the application at start) |
| `.card(..)` of a many-to-many or a morph-to; `.list(..)` or `.card(..)` of what isn't a relation | compile error | breaking (it stopped the application at start) |
| `.without_create()` on the list of a relation through others | stops the application at start: leave it out | breaking (it was ignored: such a list creates nothing) |
| `Relations::list(..)`, `card(..)` in a bound of your own (`F: IntoHas<M>`) | `X: navis::relations::ListOf<M, K>` / `CardOf<M, K>` | breaking |
| `Span::Columns(2)` on a block | `.span(Columns::Two)`, or `Span::Columns(Columns::Two)` | breaking: a grid has one to four columns, as a form's |
| `.on_record(true)` | `.on_record()`; where it was `false`, leave the call out; where it was a condition, `.when(c, \|action\| action.on_record())` after `.run(..)` | breaking |
| `.row(..)` of an action given `.run_many(..)`, `.bulk(..)` of one given `.run(..)`, an action given no run, a field's `.suffix_action(..)` of an action given `.run(..)` or `.run_many(..)` | compile error that names the kind it takes | breaking (it stopped the application at start) |
| `.on_record()` or `.shown(..)` on a bulk action or a field's action; `.run_many(..)` after them | compile error | breaking (`.on_record(true)` stopped the application at start, `.shown(..)` was ignored) |
| `.policy_for_new(..)` on a row or a bulk action | compile error | breaking (it was ignored) |
| `.policy(..)` and `.permission(..)` on one action, or either twice, or either on `Action::replicate()` | compile error: keep one; `.allowed(..)` narrows | breaking (the last one won) |
| `.allowed(..)` given twice | both must allow | behaviour (the last one won) |
| a function of your own `fn x() -> Action<Product>` that returns an action with a run | `fn x() -> impl navis::RowAction<Product>` (or `BulkAction`, `FieldAction`) | breaking: `Action<Product>` is an action not run yet |
| `Done::set(..)`, `.and_set(..)`, `Done::invalid(..)`, `.and_invalid(..)` from a field's action | `Filled::set(..)`, `.and_set(..)`, `Filled::invalid(..)`, `.and_invalid(..)` | deprecated; elsewhere they did nothing |
| a field's action whose closure only fails, `Err(..)` | `Err::<Filled, _>(..)`: the closure's answer is any type that converts into `Filled` | breaking |
| `Action::input::<T>()` | removed: the input struct is the last argument of `.run(..)`'s closure | breaking (deprecated in 0.4) |
| `Action::visible(..)` | removed: `.allowed(..)` | breaking (deprecated in 0.4) |
| a row action's closure of the record alone, `async \|product: Product\| ..` | `async \|cx: RecordContext<User, Product>\| ..`, `cx.record()`; a closure that takes the model stops the application at start | breaking (it didn't compile for a `#[model]`, deprecated in 0.4) |
| `navis::action::ByRecord` | removed | breaking |
| `RecordContext<User, Product>` in `.run_many(..)` or `.run_form(..)` | compile error: take `PageContext<User>`; the records come by position | breaking (it failed on every run) |
| `RecordContext<User, Order>` in a row action, a record's page, `edit`, `update` or `destroy` of another model | compile error | breaking (it failed on every run, or stopped the application at start on a record's page) |
| `PageContext<Customer>`, `RecordContext<Customer, ..>`, `.allowed(\|cx: &PageContext<Customer>, ..\|)` where `Customer` isn't a `navis::PanelUser` | compile error | breaking (it failed on every run) |
| a context, `allowed`, `policy` or `policy_for_new` of another `PanelUser` type than the panel's, in an action or a resource's handler, `allowed` or `fn query` | stops the application at start | breaking (it failed on every run, or quietly allowed nobody) |
| `PageContext` or `RecordContext` in a route of the application's own | compile error: the contexts are the panel's | breaking (it failed on every run) |
| — | `Parent<P>`, `Option<Parent<P>>`, `Original<M>`, `cx.operation()` | added |
| `.allowed(\|cx: &PageContext<User>, product: &Product\| ..)` on an action | `.allowed(\|cx: &RecordContext<User, Product>\| ..)`, `cx.record()` | breaking: one context, as a record page's `allowed` takes |
| a page's `allowed = admins` with `fn admins(user: &User) -> bool` | `fn admins(cx: &PageContext<User>) -> bool`, `cx.user()` | breaking (the 0.3 shape, kept in 0.4) |
| a record page's `allowed` with `fn packable(user: &User, order: &Order) -> bool` | `fn packable(cx: &RecordContext<User, Order>) -> bool`, `cx.record()` | breaking (the 0.3 shape, kept in 0.4) |
| `ScreenContext<Order>`; `.above_using(async \|cx\| ..)` with `cx.record()`, `cx.user::<User>()` | `.above_using(async \|cx: PageContext<User>\| ..)` on the list and the create page, `async \|cx: RecordContext<User, Order>\| ..` on the edit page and a record's page, `async \|\| ..` for none | breaking: `ScreenContext` is removed; the context is written, as a page's |
| `async fn badge(cx: ScreenContext<Order>)` in a resource | `async fn badge(cx: PageContext<User>)` | breaking |
| `Resource::badge` called or named as the trait's method | the resource's own function, taken out of the trait's `impl` | breaking |
| `Places<Order>` in a function of your own | `Places<InListScreen<Order>>` (or `InCreateScreen`, `InEditScreen`, `InRecordScreen`, from `navis::state`) | breaking |
| a related list's row links `/admin/posts/1/edit` | `/admin/posts/1/edit?via=authors%2F1%2Fposts` for every list, not only one that takes something away | behaviour |
| a resource's `SLUG` or a page's `slug` that isn't lower-case letters, digits, `-` and `_`, or is one of the panel's own addresses | compile error that names the fix | breaking (it stopped the application at start) |
| an address beginning or ending with `-` or `_`; a page at one of the panel's own addresses, `#[navis::page(slug = "login")]` | compile error | breaking (it was accepted; the page was never reached) |
| `const SLUG: Option<&'static str> = Some(ORDERS)`, a constant or other expression | write the text out, `Some("orders")` | breaking |
| `Orders::SLUG` of a resource without one is `None` | `Some("orders")`: the attribute writes the address it makes from the name | behaviour |
| `const GROUP: Option<&'static str> = Some("Sales");` | `const GROUP: Option<MenuGroup> = Some(SALES);`, with `pub const SALES: MenuGroup = MenuGroup::new("Sales");` defined once | breaking |
| `#[navis::page(group = "Sales")]` | `#[navis::page(group = SALES)]` | deprecated |
| `Button::link("All orders", "/admin/orders")` and other links written as text into the panel | `Button::link("All orders", navis::url::list::<Orders>())` and kin; text still works | added |
| a module or a type with the name of a page's function, beside it | rename one: `#[navis::page]` gives the page's name to a type too | breaking (rare) |
| `Panel::density_switch(false)`, `theme_switch(false)` | `.without_density_switch()`, `.without_theme_switch()`; `true` is the default: leave it out | deprecated |
| a table's `.paginated(false)` | `.without_pages()` | deprecated |
| a to-many column's `.expandable(false)` | `.without_expanding()` | deprecated |
| `Row::wrap(false)` | `.without_wrap()` | deprecated |
| a column's `.wrap(true)` | `.wrap()` | breaking |
| `Button::new_tab(true)`, `disabled(true)`; `Badge::dot(true)`; `Callout::dismissible(true)`; `Section::collapsible(true)`, `collapsed(true)`, `aside(true)`, `compact(true)`, `secondary(true)`; `Card::compact(true)`, `EmptyState::compact(true)`; `Text::mono(true)`; `Steps::vertical(true)` | the same method without the argument: `.disabled()` | breaking |
| a condition given to one of them, `Button::disabled(!order.can_ship())` | `.when(!order.can_ship(), Button::disabled)` | breaking |
| a table's or the panel's `.per_page(25)` | `.per_page(PageSize::Rows(25))`, or `PageSize::All` | breaking |
| `Length::px(0)`, `Length::percent(0)`, `Length::percent(150)` | written as they are, `0px`, `0%`, `150%` | behaviour (they were left out) |
| `Length::rem(-1.0)`, or not a number | panics where it is called; in a `const`, a compile error | breaking (it was left out) |
| `chip_values(0)` | the chip only counts the values | behaviour (it named one) |
| `.class("btn.primary")` on a block, a character a class can't hold | a debug build panics at the page that shows it; a release build leaves the character out and logs it once | behaviour (it was left out) |
| an action's `.confirm(..)` naming a placeholder its kind doesn't fill, `":titel"`, `:title` on a bulk action, `:count` on a field's action | stops the application at start | breaking (it showed as written) |
| `Panel::login_attempts(0)` | stops the application at start, naming `.without_login_limit()` for no limit | message (the framework's throttle stopped it, saying only that a limit can't be zero) |
| `.money(..)` and the other kinds' options on a record page's detail through the table's column of it | the same option right after `.detail(..)` works too, and wins on the page | additive |

`.on_record(..)` and the options in the two rows above lost an argument: rustc says to remove
it, which is right for `true` and wrong for anything else. Delete a call that said `false`, and
turn a condition into `.when(condition, ..)`. An action's `allowed` lost its second one:
rustc says the closure takes two arguments where one is expected; read the record from the
context. Nothing else compiles with a different
meaning: every other change above is a compile error that names the fix, a deprecation warning,
or a start-up check.

### Removed

What 0.3 and 0.4 deprecated is gone; each line names what replaces it.

| Removed | Use instead | Deprecated in |
|---|---|---|
| `Tone`, `Notice::tone(..)` | `Notice::color(Color::..)` | 0.3 |
| `Color::Gray` | `Color::Neutral` | 0.3 |
| `Width::Rem(..)`, `Width::Percent(..)` | `Width::exact(Length::rem(..))`, `Width::exact(Length::percent(..))` | 0.3 |
| `Screen::Small`, `Medium`, `Large`, `ExtraLarge` | `Screen::Tablet` (or `Phone`), `Tablet`, `Laptop`, `Desktop` | 0.3 |
| `ViewStyle::Entries` | `ViewStyle::Details` | 0.3 |
| `RecordView::entry(..)` | `.detail(..)` | 0.3 |
| `ActionLook` | `ButtonContent` | 0.3 |
| `Panel::row_action_look(..)`, `Table::row_action_look(..)` | `.row_action_content(..)` | 0.4 |
| column and detail `.url(..)` | `.link(..)` | 0.4 |
| column and detail `.open_in_new_tab()` | `.new_tab()` | 0.4 |
| `block::Detail::description(..)` | `.helper(..)` | 0.4 |
| `block::Text::copy(bool)`, `block::Detail::copy(bool)` | `.copyable()` | 0.4 |
| `#[navis::page(submit = save)]` with `InputForm::<T>::new()` | `InputForm::new().run(save)` | 0.4 |

A page's form without `.run(..)` now has nothing to take what it sends: a request without
`_form` answers 405.

### Fixed

- A record's page, form or save opened with a `via` that leads nowhere for the user, a related
  list of a record they can't see or no longer there, answered 403 or 404; it is the record's
  own page again, without the list's limits. A handler that takes the parent still refuses it.
- Without the script, a field's action came back to the bare form, forgetting the related list
  it was opened from and the table to go back to; it keeps both.

## [0.4.1] - 2026-12-12

### Fixed

- **A dialog over a record's page acts on its own record.** A record opened in a dialog or a
  drawer from a page that shows another record (a related record from the list on a record's
  page, for example) sent the page's forms instead of its own: Delete, after asking about the
  record in the dialog, deleted the page's record, and the dialog's other actions carried the
  page's way back. The dialog's Delete and actions now send the dialog's record.
- A field's action in the form that creates or changes a record for a picker sends that form,
  not the form under its dialog.

## [0.4.0] - 2026-12-12

### Added

- **Pages of a resource and of a record.** `#[navis::page(resource = Orders)]` puts a page under
  the resource: `/admin/orders/import` with a `PageContext`, or, with a
  `RecordContext<User, Order>`, `/admin/orders/{id}/packing`, the record read through the
  resource's scope and policy, `cx.record()`, and `allowed` taking the user and the record. Both
  sit under the resource's breadcrumbs.
- **A record's tabs.** Once a resource has pages of a record, its own page, as "Overview", and
  those pages show as tabs above them, each for those who may open it; editing stays the
  header's button.
- **Forms on pages.** `InputForm::new().run(save)` draws the fields of your `#[laravel::input]`
  struct on a page, `.fill(..)` from a model or any struct, and `save` takes what it sends,
  checked by the struct's rules first, with what is wrong under each field and no script
  needed, and answers with `Done`. On pages of a resource or a record too.
- **A form carries its handler.** The input struct is the handler's last argument, so the form
  doesn't name it again: no `InputForm::<T>`.
- **Several forms on a page**, each with its handler. A form is known by its handler's name,
  sent as `_form`, so a form shown only sometimes doesn't mix the others up; what is wrong and what was typed come back to that form only, even when two
  forms have a field of the same name.
- **Pages are handlers.** `PageContext` and `RecordContext` are extractors, so a page's
  function, and its form's handler before the input, takes any of the framework's extractors
  beside them, in any order: `Inject<Mailer>`, `Authenticated<User>`, `Section<..>`.
- **Actions are handlers.** An action's closure takes any of the framework's extractors and
  the panel's contexts, in any order, as a page does: `.run(async |cx: RecordContext<User,
  Product>, stock: Inject<Stock>, input: Restock| ..)` knows who runs it and takes a service.
  `run_many` takes the selected records after its extractors, `run_form` the record and the
  form's values. The input struct is read from the closure's last argument, and its form changed
  with `.form(..)` after `.run(..)`. See `docs/actions.md`.
- **A page's `allowed` takes the context**, as an action's and a resource's do:
  `fn(cx: &PageContext<User>) -> bool`, on a record's page `fn(cx: &RecordContext<User, Order>)
  -> bool`. The earlier `fn(&User) -> bool` and `fn(&User, &Order) -> bool` still work.
- **An action's name and label apart.** `Action::new("restock")` names it (its address, unique
  among the resource's actions of its kind, in Latin letters); its button says the name in words
  or `.label("Top up")`. A name of no Latin letters is refused where the action is made.
- **`RecordContext::into_record()`**, the record itself, to change and save it.
- **`Action::allowed(..)`**, `|cx: &PageContext<User>, record: &M| -> bool`: the button shows only
  where it says yes, and the server refuses the action elsewhere with a 403.
- **A resource is the framework's resource controller.** In its `impl`, each optional:
  `async fn store(cx: PageContext<User>, input: &StorePost, create: CreateBuilder<Post>)`,
  `async fn update(cx: RecordContext<User, Post>, input: &UpdatePost, update: UpdateBuilder<'_, Post>)`
  and `async fn destroy(cx: RecordContext<User, Post>, post: Post)`, with any of the framework's
  extractors before what Navis prepared. The input struct is read from the handler, so creating
  and editing may take different structs, each form with its own fields; Navis validates it,
  stores its files and JSON fields and fills the builder, and the handler, the links of
  `sync(..)` and the files are saved in one transaction. `invalid!(..)` in a handler shows under
  the field. `destroy` is the delete button and bulk delete.
- **What a form starts with.** The resource's `async fn create(cx: PageContext<User>) ->
  navis::Result<impl Serialize>` and `async fn edit(cx: RecordContext<User, Post>) ->
  navis::Result<impl Serialize>`, each optional, with any of the framework's extractors: what
  they answer fills the fields of the same names, on the form's page, in a dialog or a drawer
  and after "Create & create another". Without `edit` the form shows the record; what the user
  typed into a form sent back still wins.
- **Where a form goes once saved.** `AfterSave::Back` (the default), `AfterSave::View` or
  `AfterSave::Edit`, for every form with `Panel::after_create(..)` and
  `Panel::after_update(..)`, or for one with `Form::after_create(..)` and
  `Form::after_update(..)`. A record without a page the user may open, or that the user may not
  change, goes back instead.
- **`Form::without_create_another()` and `Panel::without_create_another()`** take "Create &
  create another" away.
- **`allowed` in a resource**, in place of a policy: `async fn allowed(cx: &PageContext<User>,
  operation: Operation<'_, Post>) -> bool` over every `Operation` (`ViewAny`, `View`, `Create`,
  `Update`, `Delete`) hides the buttons and refuses the routes. Not together with `policy = ..`.
- **A password left empty on the edit form** isn't sent to the input, so a `Sometimes<String>`
  keeps the old one.
- **A page form's fields** take the options of a resource form's: `.field(Message::body)` with
  `.label`, `.helper`, `.placeholder`, `.textarea()`, `.wide()`, `.span(..)` and sections;
  `#[derive(navis::Fields)]` names an input struct's fields, so a misspelled one doesn't compile.
- **`Steps`**, a route of steps: the ones reached marked, the way travelled in a colour, and an
  icon on its way to the next, such as a ship; one under another on a phone. `Step` gives a step
  an icon, a colour or a link of its own.

- **Notices from anywhere.** `Notice::new(..).send()` shows a notice from a page, a form's
  handler, a screen's blocks or code they call, on the page being drawn or on the next one. A
  notice takes `.icon(..)`, `.closes_after(..)` or `.stays_open()`, `.link(label, url)` and
  `.size(Size::Large)`.
- **`cx.date(..)` and `cx.date_time(..)`** on a page's and a screen's context write a date and a
  moment in the user's language, moments on the panel's clock, as a table's date columns show
  them.
- **`cx.date(..)` takes a moment too**: `cx.date(order.placed_at)` writes the day a `Timestamp`
  falls on in the panel's time zone, without the time.
- **`Panel::notice_position(..)`** and **`Panel::notices_close_after(..)`**: where notices pop up,
  the top end corner by default, and how long good news stays.
- **Fields per form.** On a resource's form, `.disabled_on_edit()` (filled once, then shown
  frozen), `.disabled()` (shown, never sent), `.only_on_create()` and `.only_on_edit()`. What a
  form doesn't send is dropped on the server too, so it can't be changed by hand, and a field a
  form doesn't send that its input struct requires stops the application at start. See
  `docs/forms.md`.
- **Replicate.** `actions.row(Action::replicate().except([Post::slug]))` copies a record: the
  form for a new record, filled from it but for the columns left out and its files, saved through
  the store's input and `store` like any new record. Offered to those who may create a record and
  see this one. See `docs/actions.md`.
- **`actions.without_create()`** and **`actions.without_edit()`** take one of the forms a single
  `input = ..` gives away, its buttons and its addresses.

### Changed

- Notices pop up in the top end corner, as most panels show them, instead of the bottom middle.
- One name for one thing: `Detail::helper(..)` (was `description`), `.copyable()` on `Text` and
  `Detail` (was `copy(true)`), `.link(..)` and `.new_tab()` on table columns and `RecordView` (were
  `url` and `open_in_new_tab`), and `row_action_content(..)` on `Panel` and `Table` (was
  `row_action_look`). The old names still work in 0.4, with a deprecation hint.
- A row action takes its record through `RecordContext<User, M>`: `.run(async |cx: RecordContext<User,
  Product>| ..)`, `cx.record()`. A closure of the bare record, `async |product: Product|`, no
  longer compiles for an application's model, which is an extractor of its own. `run_many`'s and
  `run_form`'s closures of before still compile.
- `Action::input::<T>()` is deprecated: the input struct is the closure's last argument.
  `Action::visible(..)` is deprecated for `.allowed(..)`, which also gets the user's context.
- **One translation rule.** Every caption you write is translated as the panel draws it, as
  column and action labels already were: a page's title and description, button labels,
  section, callout and empty-state headings and descriptions, `Heading`, `Stat` labels, `Detail`
  names, `Steps` names and notes, on your pages, on a resource's screens and among a form's
  fields. Values and free text are not, as they may be data: a `Text`'s content, a detail's
  value, a badge, and now a notice's body too, which was translated before; `cx.text(..)`
  translates those. `cx.text(..)` around a caption is no longer needed and does no harm.
- `Action::shown(..)` places an action offered with `.on_record(true)` in the record's header too:
  `Shown::Inline` is a button there, `Shown::Menu` an item of its "⋯" menu. Without it the header
  still shows a lone action as a button and more than one in the menu.
- `.on_record(true)` on a bulk action, which did nothing, stops the panel at start with a message
  naming the resource and the action: only a row action is offered on the record.
- An action's form that says what only a resource's form does, and which did nothing there, stops
  the panel at start with a message naming the action: a field's `suffix_action`/`prefix_action`,
  a `.block(..)` among its fields, `create_in`/`edit_in`/`open_in`, `after_create`/`after_update`,
  `without_create_another`, `creatable_pickers`/`editable_pickers`.
- The built-in `Action::replicate()` says "Duplicate" on its button, the plain word; its name and
  address stay `replicate`.

### Deprecated

- `#[navis::page(submit = save)]` with `InputForm::<T>::new()`: give the form its handler,
  `InputForm::new().run(save)`. The key still works in 0.4; the compiler warns where it is
  written.

### Fixed

- An own page's heading is the title the page gives, not its name in the menu.
- What is wrong under a page form's fields is said in the user's language and names each field
  by its label, as on a resource's forms; the panel also knows more of the framework's messages
  (letters only, digits, greater or less than, dates around today, files, and others).
- `Steps`' marker on its way is filled in its colour with a white icon, clear in the dark theme
  too.
- `Steps` without a moving icon leave the line after the last step reached empty; only the line
  the icon is on is half filled.
- On a phone `Steps`' moving icon has room of its own between the step it leaves and the next
  one, clear of both, one under another on a wide screen too.
- Blocks one under another in a `Section` or a `Card` keep apart: a text above a form no longer
  touches its first field's label.
- On a phone notices are compact and nearly as wide as the screen, long words such as email
  addresses wrap, and only the title is bold.
- On a phone a `Grid` of `Stat`s shows two a row instead of one card each.
- On a phone the last of an odd number of `Stat`s takes the whole row instead of sitting alone in
  half of it, and a figure too long for half the row, such as `206 179,83 US$`, takes the whole
  row rather than breaking inside the number.
- On a phone a table's sort headings keep to one line and scroll sideways.
- The dashboard's greeting card no longer has a "Sign out" button of its own: signing out is in
  the user menu, once.
- A column group's line under its name is a plain line exactly as wide as its columns, no longer
  a coloured mark that looked like a tab.
- A lone action in a record's header is drawn in its own colour, as in a row, and so is its
  question: a `Color::Danger` action is no longer a gray button.
- A field's `suffix_action` and `prefix_action` are drawn in their colour, and so is their
  question, also on the page that asks it without the script; the question fills `:label` and
  `:plural` as a row action's does.
- A record's own pages, the tabs beside its Overview, have the record's header too: Edit, the
  actions offered on the record, Delete and, opened from the table, the arrows to the same page
  of the records beside it, then the page's own actions. An action run there comes back to the
  page, and the tabs keep the table the record was opened from.
- A related list's `.without_delete()` and `.read_only()` hold on the record's page, dialog and
  form opened from its rows: they no longer offer Delete, or Edit for a read-only list, and the
  panel refuses a delete or a save sent from there. An action with
  `.permission(Permission::Delete)` is left out there, and from the list's rows, as the built-in
  delete is.
- A relation's card leads from its first value where the related table's `row_url` sends a
  row's click, as a row does, instead of always to the record's page or form.
- A page's `InputForm` is checked as a resource's form is: a section with no field after it, or
  a field spanning more columns than the form has, stops with a message naming the input struct
  and the field, instead of being drawn wrong.

## [0.3.0] - 2026-12-10

### Added

- **Pages of your own.** `#[navis::page]` on an `async fn(cx: PageContext<User>) ->
  navis::Result<Page>` adds a page to the panel and its menu (`slug`, `label`, `icon`,
  `group`, `sort`, and `allowed` for who may open it). A page is built of blocks with no HTML:
  `Section`, `Grid`, `Row`, `Card`, `Heading`, `Text`, `Button`, `Badge`, `Callout`,
  `EmptyState` and `Stat` (with a trend and a sparkline drawn on the server), each with its
  options and the same settings for padding, margin, width, height, columns and screens
  (`Space`, `Span`, `Size`, `Look`, `Weight`, `Justify`, `Side`). `cx.text`, `cx.money` and
  `cx.number` write words and amounts in the user's language.
- **Badges in the menu**: a page's `badge = fn` and a resource's `fn badge` put a `Badge`
  beside them, such as how many records wait.
- **`Form::block(..)`** puts a block among a form's fields. A form is now built of the same blocks.
- **`Detail`**, a name and its value as a record's page shows them, for pages of your own; text
  is taken wherever a block is. A record's page is now built of the same blocks.
- **Blocks on a resource's screens.** `fn screens(..)` puts blocks of your own in the header,
  above, below or beside the list, the create and edit pages and a record's page:
  `.above(block)` the same every time, `.above_using(async |cx| ..)` worked out on each visit,
  with `cx.record()` and `cx.user::<User>()`.
- **Theme.** `Panel::theme(Theme)` sets one colour for each role of `Color`
  (`.primary("#16a34a")`, `.neutral(..)`, `.success(..)`, `.warning(..)`, `.danger(..)`,
  `.info(..)`; every neutral shade of both themes is worked out from the neutral one), fonts
  the application serves (`Font::file(..)`), corners, content width, the theme a user starts
  in, and stylesheets of the application's own, all as CSS variables, with no build step.
  `Panel::logo(Logo)` puts a logo, with its dark version, in place of the mark and name, and
  `Panel::favicon(..)` sets the tab's icon.
- **One way to say a size.** `Width` (`Narrow`, `Medium`, `Wide`, `Full`, `Auto`, `Fr(n)`),
  `Height` (`Small`, `Medium`, `Large`) and, for an exact size, `Length::px(..)`,
  `Length::rem(..)` and `Length::percent(..)`, taken wherever a width or a height is: a
  column's `.width(Width::Medium)`, `.min_width(Length::rem(8.0))`, the theme's content
  width, the logo's height.
- **Buttons with labels only.** `ButtonContent::Label` shows a row's action buttons by their
  labels, without their icons.

### Changed

- `Color::Gray` is now `Color::Neutral`, and notices take a `Color` too:
  `Notice::new(..).color(Color::Info)`. `Color::Gray`, `Notice::tone` and `Tone` still work
  in 0.3, with a hint to the new names.
- A record page's values are details: `RecordView::detail(..)` and `ViewStyle::Details`
  (`RecordView::entry` and `ViewStyle::Entries` still work in 0.3, with a hint).
- `Screen` is named by device: `Phone`, `Tablet`, `Laptop`, `Desktop`, `Wide`. The old names
  still work in 0.3.
- `ActionLook` is now `ButtonContent`; `Width::Rem(n)` and `Width::Percent(n)` are
  `Width::exact(Length::rem(..))` and `Width::exact(Length::percent(..))`. The old names
  still work in 0.3.
- **One spacing scale.** Every gap, padding and margin is a step of `--nv-space-1` to
  `--nv-space-10`, which a stylesheet may change.

### Fixed

- A request that fails before its session starts, under the panel's path, gets the panel's
  error page instead of a bare one.

## [0.2.1] - 2026-12-09

### Fixed

- **Bulk delete is all or none.** The selected records are deleted in one transaction: when the
  database refuses one of them, none is deleted. Their files are removed after the commit.
- **Dialogs cover the whole window.** A modal, a slide-over and their backdrop reach the
  window's edge, and the page behind no longer shifts when they open.
- **One read per record page.** A record's edit page, edit dialog and own page read the record
  once, also when the resource offers actions on the record.
- **A bounded draft.** The form a user leaves to choose a record without the script is kept in
  the session within 32 KiB; the longest values are left out first.
- **Pickers of many records without the script** are a compact select with "Choose…" at its end,
  instead of an empty list box with a button under it.
- **File sizes** under a kilobyte read "12 bytes", in the language's own plural.
- **Confirmations** that ask their own question show no generic text under it, and long questions
  wrap evenly.
- **Copy buttons** on a record's page show on hover, as in a table; without the script, which
  copying needs, they aren't shown.
- A selected row keeps its tint under the pointer, chosen values in the filter menu are no
  longer in the accent colour, and a line sets Delete apart from the other items of a menu.

## [0.2.0] - 2026-12-09

### Added

- **Relations.** A resource names the relations it shows in its attribute,
  `#[navis::resource(relations(customer, lines), sync(collections))]`, by the model's own
  methods, so a typo doesn't compile: belongs-to, has-one, has-many, many-to-many, and
  has-many-through and has-one-through (`lines(through = Customer::orders)`, read only).
  `by = ..` names the relation back when there are two, `owner = ..` the related column a key
  holds, `join = ..` a many-to-many's join row. Every related model has a resource of its own,
  and its scope, policy and title apply wherever its records show. The panel checks the
  relations at start and names what to change.
- **Pickers.** A belongs-to's field picks the related record: a select, with search above ten
  records, that asks the server as the user types above 50 and loads the next ones as the list
  scrolls. `.options(..)` narrows the records offered, `.record_title(..)` names them the field's
  own way, and `.creatable(true)` and `.editable(true)` create or change the related record in
  its own form over this one (`Form::creatable_pickers` / `editable_pickers` and the same on
  `Panel` set them for a form or the whole panel). Every key sent is checked against the records
  offered before anything is saved. Without the script, "Choose…" opens a page to pick on and
  comes back with the form as it was, passwords and files aside.
- **Many-to-many in forms.** A relation in `sync(..)` is a field that picks many records, saved
  with the record in one transaction; links to records the user doesn't see, or that the field's
  `.options(..)` leaves out, are kept.
- **Relation columns.** A belongs-to shows the related record's title or a column of it
  (`.show(Customer::name)`), links to its record, searches and sorts by it, and says "Hidden"
  where the user doesn't see it. A has-many or many-to-many shows its records' titles
  (`.at_most(n)`), or `.count()`, `.exists()`, `.sum(..)`, `.max(..)`, `.min(..)` and `.avg(..)`
  of them, sortable. A click on "+N" after the titles shows all of them in the cell, as wide as
  the column, and "Show less" hides them, without the script too; `.expandable(false)` names the
  rest in a tooltip instead. The related records of a page are read in a fixed number of
  queries.
- **Relation filters.** By a belongs-to's or many-to-many's records, with chips that name them;
  by whether a row has related records; `.presence()`, `.records()` and `.at_least()` choose
  among these.
- **Related lists.** `fn relations` lists a record's has-many and many-to-many records under its
  form: the related resource's own table, with its search, sort, filters, pages and actions, a
  Create button in its toolbar that fills in the record, and a page of its own.
  `.without_create()`, `.without_edit()`, `.without_delete()` and `.read_only()` take parts
  away. Without `fn relations`, a list is shown for each has-many, has-one, through and
  many-to-many relation named, except a many-to-many in `sync(..)`, which the form edits.
  Several lists show as tabs with the related resource's icon and a count that follows records
  attached, created or deleted, and the open tab is in the address;
  `Relations::layout(RelatedLayout::Stacked)` or `Panel::related_layout(..)` shows them one
  after another instead.
- **Many-to-many lists** attach and detach records, create and link one, and show a join row's
  boolean as a switch with `.join_toggle(..)`; `.without_attach()` and `.without_detach()`.
- **Cards.** `.card(..)` shows a belongs-to's or a has-one's record above the related lists:
  the values the related resource's table shows, with View and Edit as the user may read or
  change it. They follow changes made in the lists below without a reload.
- **Record pages.** Every record has a read-only page at `{panel}/{resource}/{key}`: its values
  laid out like its form (or its table's columns without a form), each shown as the table shows
  it, with the cards and related lists of its edit page under them, and Edit, the record's
  actions and Delete in its header. The eye on a row and a click on the row open it, and a
  related record's title leads to it. `fn view` lays it out with `RecordView::entry(..)`,
  sections and columns; `RecordView::open_in(..)` and `Panel::view_in(..)` open it in a modal or
  a drawer; `Actions::without_view()` takes it away; a resource whose form edits in a drawer or a
  modal shows its records in the same kind of window, unless it has cards or related lists, which
  only its own page shows. In a dialog the page offers to open on a page of its own, and walks
  from record to record in the same dialog. The policy's `view` decides who reads it.
- **From record to record.** A record's page opened from the table leads to the records before
  and after it there, in the table's search, filters, sort and pages, by two arrows in its
  header or ← and →; E opens its form, and its back link returns to the table as it was left.
- **A record page's values and sections.** After `RecordView::entry(..)`:
  `.label_position(LabelPosition::Inline | Hidden)`, `.placeholder(..)`, `.hint(..)`,
  `.helper(..)`, `.prefix(..)`, `.suffix(..)`, `.tooltip(..)`, `.url(..)` with
  `.open_in_new_tab()`, `.copyable()`, `.icon(..)` and `.color(..)`; `.labels(..)` for the whole
  page. A section may be `.collapsible()`, `.collapsed()` or `.aside()`.
  An empty value shows its placeholder; `.empty(Empty::Hide)` for the page or a value, or
  `Panel::view_empty(..)`, leaves it out instead, and a section whose values are all empty.
  `RecordView::style(ViewStyle::DisabledForm)` or `Panel::view_style(..)` shows the record's edit
  form with every control disabled instead.
- **Actions on a record.** `Action::on_record(true)` offers a row action in the header of the
  record's page, edit page and edit dialog too; with Delete, they make one "⋯" menu. Run from
  there, the action comes back to the record.
- **Selects with search** over selects of more than ten values or records and lists of more than
  seven of an enum's values, in forms and filters, showing an enum's values in words with their icons and colours;
  `.searchable()` asks for one anyway.
- **A calendar** beside date, time and date-time boxes and in date range filters, in the panel's
  language, with the week starting on the language's first day or `Panel::first_day(..)`.
- **Form columns.** `Panel::form_columns(..)`, a form's or section's `.columns(..)` and a field's
  `.span(..)` lay fields out in one to four columns.
- **Dialogs and unsaved changes.** A click on the dimmed page closes a dialog or a drawer as
  Escape does. A form with changes asks before its dialog closes or the user leaves it (a link,
  back, reload, closing the tab); nothing asks when nothing changed or after a save.
  `Form::close_on_click_away(..)`, `Form::warn_unsaved(..)` and the same on `Panel` turn them
  off.
- **Column widths.** `.width(Width::Fr(2))`, `Width::Rem(..)`, `Width::Percent(..)` or
  `Width::Auto`, `.min_width(..)`, `.max_width(..)` and `.wrap(true)` on a column. Without them
  a table that fits its card gives its room to spare to its text columns, which then show their
  values whole.
- **Row actions.** `Table::row_actions(RowActions::Menu | Inline | FirstInline(n))` and the same
  on `Panel`, `Action::shown(Shown::Inline | Shown::Menu)` for one action, and
  `row_action_look(ActionLook::Icon | IconAndLabel)`. Each action keeps its place down the
  table, an empty one where a row's action is hidden; Delete stays the last; on a phone more
  than one button folds into the row's menu.
- **Page sizes.** `Table::page_sizes([PageSize::Rows(20), PageSize::All])`,
  `.paginated(false)` and `.extreme_page_links(true)`, and `Panel::page_sizes(..)`,
  `Panel::per_page(..)` and `Panel::extreme_page_links(..)` for every table.
- **Dashboard.** It greets the signed-in user, with a sign-out button, and shows a card for each
  resource of the menu with how many records the user sees and, when the policy allows, a button
  that creates one.
- `Table::chip_values(..)` and `Panel::chip_values(..)`: how many values a filter's chip names
  before "+N"; picked values of a select with search fold the same way.
- `Done::invalid(column, message)`: a field's action that can't run says why at its field.
- `.with_seconds()` on a column of times.
- `.visible_from(Screen::..)` shows a column only in a window at least that wide.
- `const IN_MENU: bool = false` keeps a resource out of the menu.
- Until the application sets its own mark, the browser's tab and a phone's home screen show the
  Navis logo.
- Guides in `docs/`: tables and filters, forms, relations, record pages.

### Changed

- Navis needs Laravel Rust 0.3.
- A form whose page went stale is answered with a 403 marked `X-CSRF-Error: token-mismatch`,
  as Laravel Rust 0.3 sends it, instead of a 419; the panel still shows its "This page has
  expired" page, and the script its general notice, not the one for a refusal.
- Times in tables show to the minute; `.with_seconds()` shows the seconds.
- An enum column without a badge shows its values in words, translated, with its icons and
  colours, and the table's search finds them by those words.
- Money fields and a money filter's boxes show the currency's code (`USD`) instead of a symbol.
- Create buttons, a new record's form title and a picker's create button read
  "Order: new record" in every language, and a picker's edit button "Customer: edit".
- A generated form labels a belongs-to's key by its relation ("Author", not "Author id").
- A record with none of the usual naming columns is titled by its table's first unique column
  (an order's number) before falling back to its key.
- A filter set to many values names two of them and counts the rest in its chip.
- "Select an option" in a select reads as a hint, in the muted colour of a placeholder.
- On a narrow window a table's search fills its row, and a long value ends in an ellipsis that
  fades out under the sticky row actions.
- A column heading longer than its column ends in an ellipsis, with its whole text where the
  pointer rests.
- A heading over a column that keeps to its values' width (an icon, a number, a date, a badge)
  ends in an ellipsis sooner, so it doesn't widen the column far past its values.
- A table a little too wide for the window fits it by showing its texts shorter, all but the
  record's title, which keeps its whole width; when shorter texts aren't enough, the table
  scrolls.
- An edit page's and an edit dialog's Delete sits in their header, outlined in red; the form's
  own buttons are Save and Cancel.
- The sidebar folds to its rail of icons, and back, by a button in its own head; the top bar's
  button opens the menu on a narrow window.
- `nv.link(..)` without an `href` draws a button that looks like a link; `type="submit"` lets
  it submit its form.
- A form opened in a dialog shows as soon as it arrives.
- With the script, a date or date-time box shows and takes the date in the panel's language
  (31.03.2027 in Ukrainian or German, 03/31/2027 in American English), with the pattern as its
  placeholder, rather than in the browser's; the value sent stays `2027-03-31`.
- The header of a dialog or drawer, with its buttons, stays in view while the window scrolls.
- Notifications show in the bottom corner, above a dialog's buttons, so they never cover the
  buttons of a page's header.

### Fixed

- In debug mode, the framework's page for a failure under the panel's path shows with its own
  styles, under the panel's Content-Security-Policy: its style and script carry the request's
  nonce.
- A text area in a dialog or drawer gets its full height.
- The sidebar keeps its colour to the bottom of a page longer than the window.
- While a dialog or drawer is open the page behind it doesn't scroll and shows no scroll bar,
  and the dialog scrolls in one place, not two.
- A tooltip over a button in a dialog or drawer shows over the dimmed page, not under it.
- The filter menu keeps its width when a filter in it is set.
- After the session ended, saving a form, running an action or changing the table's search,
  filters or page opens the sign-in page as a whole page, and signing in comes back to the page
  the user was on. Before, the sign-in page showed inside the current page. When the request came
  from a dialog or a drawer over the table (a record's form or its page), signing in opens that
  form or page on its own, not the table behind it.
- A form the browser sends without the script after the session ended, such as a record's
  delete, comes back after signing in to the page it was sent from; from a record's window
  over the table, to that record's page. Before, signing in led to the dashboard.
- After the session ended, saving the column manager's choice, searching in a picker and
  previewing markdown open the sign-in page too, and signing in comes back to the page. Before,
  they failed without a word, and the preview showed the sign-in page in its place.
- Saving a form with a file field on its own page opens the table from its top. Before, the
  table showed scrolled as far down as the form had been.
- The "This page has expired" page no longer shows a large status number above its card.
- Deleting a record from its page, or from its form opened from its page, leads to the table
  the page was opened from. So does an action that takes the record out of the user's sight.
  Before, the user landed on "Page not found" for the record just deleted. A record's page
  reached again after one of its actions still leads back to its table, not to itself.
- The policy is asked each question about a record once per request. Before, a table asked
  the same `update` for the row's edit link and for each of its actions, so a policy that
  queries the database ran several queries per row.
- Saving a record whose title holds a control character, such as DEL pasted from elsewhere,
  from a picker's dialog or with the script answers normally. Before, the record was saved but
  the answer was an error.
- An action run from a record's page opened from the table comes back to the page with its
  arrows to the records on either side. Before, the arrows were gone.
- A field action keeps a field of words as it was. Before, it added an empty word, shown as
  an empty chip.
- On a phone, a window's header with buttons shows the title on a row of its own, in whole
  words, and the full title on hover. Before, a long title broke in the middle of a word.
- Notifications show at the foot of the window in its middle. Before, in the corner, they
  covered the actions of a table's last visible row.
- A table that fits only with its record's title shortened too shortens it, rather than sending
  its last columns under the row actions.

### Upgrading from 0.1

- Navis needs Laravel Rust 0.3: follow its upgrade guide for the application (migrations take
  `Transaction`, `laravel::db::sqlx` is gone).
- A resource's policy needs a `view(user, record)` method too: whether the user may read the
  record on its own page.
- A row's click, and a related record's title in a table, open the record's own page where the
  policy allows `view`; `Actions::without_view()` keeps the earlier way, to the form.
- The texts of the create buttons changed: an application that translated `"Create :label"` or
  `"New :label"` translates `":Label: new record"` instead, and `":Label: edit"` for a picker's
  edit button. A language may word its own phrase for a resource with the keys
  `"Create customer"` and `"Edit customer"` (the label in lower case).
- Times show to the minute: add `.with_seconds()` to columns that need the seconds.
- A column of an enum without a badge now shows words instead of the stored values.
- `pick` and `related` are now the panel's own pages: a resource with one of them as its slug
  stops the application at start; give it another `const SLUG`.

## [0.1.2]

### Changed

- README: trimmed to what Navis does today. No code changes.

## [0.1.1]

### Changed

- A range filter (from and to, numbers or dates) applies when you are done with it: on Enter, its
  Apply button, or when you leave its form, instead of as you type the first box. A filter changed
  from the filter menu keeps the menu open on its form rather than jumping to the new chip.
- On a narrow window the table leaves out the column groups' row, which there was mostly an empty
  band; on a wider one a group's name keeps to the visible start of the table while its columns
  are in view.
- The row actions' column has a soft shade at its edge, in light and dark, only while more of the
  table is under it, instead of a hard line.
- The sticky top bar is opaque, so the page no longer shows through it as it scrolls.
- A required field's star no longer takes room in its label's line, so the fields of a row line
  up in every browser.
- The README shows the panel with full screenshots of the demo, light and dark, on a desktop and a
  phone.
- README: a Support section.

## [0.1.0] - 2026-12-06

The first public release.

- **Tables** from the model or chosen columns: text, badges, money, numbers, dates, booleans and
  computed columns; search, sorting, pagination, column groups and a column manager; a sticky
  actions column.
- **Filters** by column type, kept in the address, in one menu with a chip for each set filter.
- **Forms** from the model and the application's `#[laravel::input]` struct, with the built-in
  field kinds (Markdown, files, tags, repeating rows, key-value pairs and more), sections and
  conditional fields, as a page, a modal or a slide-over.
- **Actions** on a record, on the selected rows and inside a form field, with confirmation, their
  own input, queued jobs and the model's policy checked on the server; delete is one of them.
- **CSV export** of the current table, streamed.
- **Query scoping**: a resource says which records a user sees, and lists, exports, actions and
  edits follow it.
- **Twelve languages** built in.
- A strict Content-Security-Policy on every page, a core that works without JavaScript, and
  templates that render under strict undefined checks.

[0.4.0]: https://github.com/axvilab/navis-rs/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/axvilab/navis-rs/compare/v0.2.1...v0.3.0
[0.2.1]: https://github.com/axvilab/navis-rs/compare/v0.2.0...v0.2.1
[0.2.0]: https://github.com/axvilab/navis-rs/compare/v0.1.2...v0.2.0
[0.1.2]: https://github.com/axvilab/navis-rs/releases/tag/v0.1.2
[0.1.1]: https://github.com/axvilab/navis-rs/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/axvilab/navis-rs/releases/tag/v0.1.0

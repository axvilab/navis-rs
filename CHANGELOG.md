# Changelog

All notable changes to Navis are written down here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the versions follow
[Semantic Versioning](https://semver.org/) (0.x: the API may still change between minor versions).

## [Unreleased]

### Added

- **Actions on a record's form.** `Action::on_record(true)` offers a row action in the header of
  the record's edit page and edit dialog too; with Delete and more, they are one "⋯" menu. Run
  from there, the action comes back to the record's page.
- **Relations.** A resource names the relations it shows in its attribute,
  `#[navis::resource(relations(customer, lines), sync(collections))]`, by the model's own
  methods, so a typo doesn't compile. Belongs-to, has-one, has-many, many-to-many, and
  has-many-through and has-one-through (`lines(through = Customer::orders)`, read only).
  `by = ..` names the relation back when there are two, `owner = ..` the related column a key
  holds, `join = ..` a many-to-many's join row. Every related model has a resource of its own,
  and its scope, policy and title apply wherever its records show. The panel checks the
  relations at start and names what to change.
- **Pickers.** A belongs-to's field picks the related record: a select, with search above ten
  records, that asks the server as the user types above 50 and loads the next ones as the list
  scrolls. `.options(..)` narrows the records offered, `.record_title(..)` names them the field's
  own way, `.creatable(true)` and `.editable(true)` create or change the related record in its
  own form over this one, and `Form::creatable_pickers` / `editable_pickers` and
  `Panel::creatable_pickers` / `editable_pickers` set them for a form or the whole panel. Every
  key sent is checked against the records offered before anything is saved. Without the script,
  "Choose…" opens a page to pick on and comes back with the form as it was, passwords and files
  aside.
- **Many-to-many in forms.** A relation in `sync(..)` is a field that picks many records, saved
  with the record in one transaction; links to records the user doesn't see, or that the
  field's `.options(..)` leaves out, are kept.
- **Relation columns.** A belongs-to shows the related record's title or a column of it
  (`.show(Customer::name)`), links to its form, searches and sorts by it, and says "Hidden" where
  the user doesn't see it. A has-many or many-to-many shows its records' titles (`.at_most(n)`),
  or `.count()`, `.exists()`, `.sum(..)`, `.max(..)`, `.min(..)` and `.avg(..)` of them, sortable.
  Related records of a page are read in a fixed number of queries.
- **Relation filters.** By a belongs-to's or many-to-many's records, with chips that name them;
  by whether a row has related records; `.presence()`, `.records()` and `.at_least()` choose
  among these.
- **Related lists.** `fn relations` lists a record's has-many and many-to-many records under its
  form: the related resource's own table, with its search, sort, filters, pages and actions, a
  create button that fills in the record, and a page of its own. `.without_create()`,
  `.without_edit()`, `.without_delete()` and `.read_only()` take parts away. Without
  `fn relations`, a list is shown for each has-many, has-one, through and many-to-many relation
  named, except a many-to-many in `sync(..)`, which the form edits.
- **Many-to-many lists** attach and detach records, create and link one, and show a join row's
  boolean as a switch with `.join_toggle(..)`; `.without_attach()` and `.without_detach()`.
- **Cards.** `.card(..)` shows a belongs-to's or a has-one's record under the form, above the
  related lists.
- **Selects with search** over selects of more than ten values and lists of more than seven,
  in forms and filters, showing an enum's values in words with their icons and colours;
  `.searchable()` asks for one anyway. Picked values beyond the panel's `chip_values` fold into
  "+N".
- **A calendar** beside date, time and date-time boxes and in date range filters, in the panel's
  language, with the week starting on the language's first day or `Panel::first_day(..)`.
- **Form columns.** `Panel::form_columns(..)`, a form's or section's `.columns(..)` and a field's
  `.span(..)` lay fields out in one to four columns.
- `Done::invalid(column, message)`: a field's action that can't run says why at a field.
- `.with_seconds()` on a column of times.
- `.visible_from(Screen::..)` shows a column only in a window at least that wide.
- `Table::chip_values(..)` and `Panel::chip_values(..)`: how many values a filter's chip names
  before "+N".
- `const IN_MENU: bool = false` keeps a resource out of the menu.
- **Dialogs close on a click beside them, and forms ask before changes are lost.** A click on
  the dimmed page closes a dialog or a drawer as Escape does. A form with changes asks before
  its dialog closes or the user leaves it (a link, back, reload, closing the tab); nothing asks
  when nothing changed or after a save. `Form::close_on_click_away(..)`,
  `Form::warn_unsaved(..)` and the same on `Panel` turn them off.
- **Related lists as tabs.** A record with several related lists shows them as tabs with the
  related resource's icon and a count; the open tab is in the address and the others load when
  opened. `Relations::layout(RelatedLayout::Stacked)` or `Panel::related_layout(..)` shows them
  one after another instead.
- **Expandable lists in cells.** A click on "+N" after a to-many column's titles shows all of
  them in the cell and "Show less" hides them, without the script too;
  `.expandable(false)` names the rest in a tooltip instead.
- **Column widths.** `.width(Width::Fr(2))`, `Width::Rem(..)`, `Width::Percent(..)` or
  `Width::Auto`, `.min_width(..)`, `.max_width(..)` and `.wrap(true)` on a column. Without them
  a table that fits its card gives its room to spare to its text columns, which then show
  their values whole.
- **Row action placement.** `Table::row_actions(RowActions::Menu | Inline | FirstInline(n))`
  and the same on `Panel`, `Action::shown(Shown::Inline | Shown::Menu)` for one action, and
  `row_action_look(ActionLook::Icon | IconAndLabel)`. Delete stays the last; on a phone more
  than one button folds into the row's menu.
- **Page sizes.** `Table::page_sizes([PageSize::Rows(20), PageSize::All])`,
  `.paginated(false)` and `.extreme_page_links(true)`, and `Panel::page_sizes(..)`,
  `Panel::per_page(..)` and `Panel::extreme_page_links(..)` for every table.
- **Record pages.** Every record has a read-only page at `{panel}/{resource}/{key}`: its values
  laid out like its form (or its table's columns without a form), each shown as the table shows
  it, with the cards and related lists of its edit page under them, and Edit, the record's
  actions and Delete in its header. The eye on a row and a click on the row open it, and a
  related record's title leads to it. `fn view` lays it out with `RecordView::entry(..)`,
  sections and columns; `RecordView::open_in(..)` and `Panel::view_in(..)` open it in a dialog
  or a drawer; `Actions::without_view()` takes it away. The policy's `view` decides who reads it.
- Guides in `docs/`: tables and filters, forms, relations, record pages.

### Changed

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
- A form opened in a dialog shows as soon as it arrives.
- An edit page's and an edit dialog's Delete sits in their header, outlined in red; the form's
  own buttons are Save and Cancel.
- A related list's Attach and Create buttons sit in its table's toolbar.
- A column heading longer than its column ends in an ellipsis, with its whole text where the
  pointer rests.
- The sidebar folds to its rail of icons, and back, by a button in its own head; the top bar's
  button opens the menu on a narrow window.
- A related list's tab count, and the cards above the lists, follow a record attached, created
  or deleted in its list, without a reload.
- Until the application sets its own mark, the browser's tab and a phone's home screen show the
  Navis logo (an icon file, a 32 px and a 180 px picture); a mark set with `Panel::mark(..)` is
  the tab's icon, as before.
- A row's action buttons keep their places down the table: a row whose action is hidden leaves
  its place empty, and `RowActions::FirstInline(n)` counts the table's actions, not the row's.
- The dashboard greets the signed-in user, with a sign-out button, and shows a card for each
  resource of the menu with how many records the user sees and, when the policy allows, a
  button that creates one. One count query per resource.

### Fixed

- In debug mode, the framework's page for a failure under the panel's path shows with its own
  styles: the panel's Content-Security-Policy isn't sent with it.
- A text area in a dialog or drawer gets its full height.
- The sidebar keeps its colour to the bottom of a page longer than the window.

### Upgrading from 0.1

- The texts of the create buttons changed: an application that translated `"Create :label"` or
  `"New :label"` translates `":Label: new record"` instead, and `":Label: edit"` for a picker's
  edit button. A language may word its own phrase for a resource with the keys
  `"Create customer"` and `"Edit customer"` (the label in lower case).
- Times show to the minute: add `.with_seconds()` to columns that need the seconds.
- A column of an enum without a badge now shows words instead of the stored values.
- A resource's policy needs a `view(user, record)` method too: whether the user may read the
  record on its own page.
- A row's click, and a related record's title in a table, open the record's own page where the
  policy allows `view`; `Actions::without_view()` keeps the earlier way, to the form.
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

[0.1.2]: https://github.com/axvilab/navis-rs/releases/tag/v0.1.2
[0.1.1]: https://github.com/axvilab/navis-rs/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/axvilab/navis-rs/releases/tag/v0.1.0

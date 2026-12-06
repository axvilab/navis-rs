# Changelog

All notable changes to Navis are written down here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the versions follow
[Semantic Versioning](https://semver.org/) (0.x: the API may still change between minor versions).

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

# Contributing to Navis

An admin panel for Laravel Rust. Crate `navis` (+ `navis-macros`), demo app in `demo/`.

## Rules

- One task, one commit. Never mix a feature with a refactor or a cleanup. If you notice
  something else that should change, mention it in the pull request instead of fixing it.
- Don't rewrite code that works and is not part of the task: no renames, no moving files, no
  "while I'm here" changes.
- Before adding a dependency or a vendor file, check whether the code base already does it
  (`navis.js` has its own drag and drop, tooltips, dialogs). Ask before adding any dependency.
- Front end: htmx + idiomorph + `navis/public/js/navis.js`. No Alpine or any other JS framework,
  no inline handlers or scripts (CSP with a nonce). The core (sign-in, navigation, the list
  with search, sort, filters and pages, forms, delete, actions) works without `navis.js`;
  conveniences (dragging, column groups, instant theme and density, animations, charts) may
  need it, and without it disappear or simplify, never break the page. The native element stays in the markup;
  the calendar and the select with search come from the vendored libraries in
  `navis/public/vendor`, styled by navis.css. Don't write such widgets from scratch.
- Public API: one `column(..)` and one `field(..)` with the kind as a method. No `TextColumn`-style
  types. Our vocabulary, not another product's.
- Writing goes only through the application's `#[laravel::input]` struct.
- No `unwrap`/`expect` outside tests. Errors at boot name what is wrong.
- Every user-facing string goes through `__()` and has a Ukrainian translation in
  `navis/lang/uk.json`.
- Code, comments, docs and commit messages in English.

## Commands

Run every cargo command with this prefix: the build gets a memory cgroup of its own and the
lowest CPU and disk priority, so it can't take the IDE down. Never run two cargo commands at once.

```sh
# fast loop
CARGO_BUILD_JOBS=8 systemd-run --user --scope -q -p MemoryHigh=8G -p MemoryMax=12G nice -n 19 ionice -c3 cargo test -p navis --features sqlite
# templates under Strict
NAVIS_TEST_STRICT_TEMPLATES=1 CARGO_BUILD_JOBS=8 systemd-run --user --scope -q -p MemoryHigh=8G -p MemoryMax=12G nice -n 19 ionice -c3 cargo test -p navis --features sqlite
# compile-fail suite (trybuild), ignored by the runs above
CARGO_BUILD_JOBS=8 systemd-run --user --scope -q -p MemoryHigh=8G -p MemoryMax=12G nice -n 19 ionice -c3 cargo test -p navis --features sqlite --test compile_fail -- --ignored
# PostgreSQL and MySQL for tests
docker compose up -d
NAVIS_TEST_POSTGRES_URL=postgres://postgres:secret@127.0.0.1:55432/postgres \
  CARGO_BUILD_JOBS=8 systemd-run --user --scope -q -p MemoryHigh=8G -p MemoryMax=12G nice -n 19 ionice -c3 cargo test -p navis --features postgres
NAVIS_TEST_MYSQL_URL=mysql://root:secret@127.0.0.1:53306/navis \
  CARGO_BUILD_JOBS=8 systemd-run --user --scope -q -p MemoryHigh=8G -p MemoryMax=12G nice -n 19 ionice -c3 cargo test -p navis --features mysql
CARGO_BUILD_JOBS=8 systemd-run --user --scope -q -p MemoryHigh=8G -p MemoryMax=12G nice -n 19 ionice -c3 cargo clippy --workspace --tests --features navis/sqlite -- -D warnings
CARGO_BUILD_JOBS=8 systemd-run --user --scope -q -p MemoryHigh=8G -p MemoryMax=12G nice -n 19 ionice -c3 cargo fmt --all --check
# the demo: http://127.0.0.1:8095/admin
cp -n demo/.env.example demo/.env && CARGO_BUILD_JOBS=8 systemd-run --user --scope -q -p MemoryHigh=8G -p MemoryMax=12G nice -n 19 ionice -c3 cargo run -p demo
```

Rust 1.99+ (laravel-rust 0.2 requires it).

### Icons

`Icon` and its shapes (`navis/src/icon/variants.rs`, `navis/src/icon/lucide.rs`) are generated
from the `lucide-static` npm package. To move to a new Lucide release:

```sh
curl -sO https://registry.npmjs.org/lucide-static/-/lucide-static-1.84.0.tgz
tar xzf lucide-static-1.84.0.tgz          # unpacks into ./package
cargo xtask icons package
cargo fmt --all
```

Then update the version in `navis/THIRD-PARTY-LICENSES`.

## Done means

1. Tests pass on SQLite; on PostgreSQL and MySQL when the change touches queries.
2. clippy and fmt are clean.
3. A change that shows on screen is checked in the demo in a browser, light and dark theme, with
   the CSP on, and nothing overflows at the compact density or on a narrow window.
4. The pull request says what changed, how it was checked, and what was noticed but left alone.

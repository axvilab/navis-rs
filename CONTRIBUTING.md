# Contributing to Navis

An admin panel for Laravel Rust. Crate `navis` (+ `navis-macros`), demo app in `demo/`.

## Rules

- One task, one commit. Never mix a feature with a refactor or a cleanup. If you notice
  something else that should change, mention it in the pull request instead of fixing it.
- Don't rewrite code that works and is not part of the task: no renames, no moving files, no
  "while I'm here" changes.
- A new dependency or vendor file needs an issue first: say what it's for and why the code base
  can't do it already (`navis.js` has its own drag and drop, tooltips and dialogs).
- Front end: htmx + idiomorph + our own `navis.js`. Its source is in files by topic,
  `navis/resources/script/*.js`, which `navis/build.rs` joins; a new file goes in its list. What
  only some pages need is a file of its own in `navis/public/js`, loaded where an element names
  it (`data-part` and `data-script`, see `loadParts` in `shared.js`). With `APP_DEBUG` on,
  `cargo check` is enough for a running demo to serve an edited script.
- No Alpine or any other JS framework, no inline handlers or scripts (CSP with a nonce). The core
  (sign-in, navigation, the list with search, sort, filters and pages, forms, delete, actions)
  works without `navis.js`; conveniences (dragging, column groups, instant theme and density,
  animations, charts) may need it, and without it disappear or simplify, never break the page. The
  native element stays in the markup; the calendar and the select with search come from the
  vendored libraries in `navis/public/vendor`, styled by navis.css. Don't write such widgets from
  scratch.
- Public API: one `column(..)` and one `field(..)` with the kind as a method. No `TextColumn`-style
  types. Our vocabulary, not another product's.
- Writing goes only through the application's `#[laravel::input]` struct.
- No `unwrap`/`expect` outside tests. Errors at boot name what is wrong.
- Every user-facing string goes through `__()` and has a Ukrainian translation in
  `navis/lang/uk.json`.
- Code, comments, docs and commit messages in English.

## Commands

```sh
cargo test -p navis --features sqlite
# templates under Strict
NAVIS_TEST_STRICT_TEMPLATES=1 cargo test -p navis --features sqlite
# compile-fail suite (trybuild), ignored by the runs above
cargo test -p navis --features sqlite --test compile_fail -- --ignored

# PostgreSQL and MySQL
docker compose up -d
NAVIS_TEST_POSTGRES_URL=postgres://postgres:secret@127.0.0.1:55432/postgres \
  cargo test -p navis --features postgres
NAVIS_TEST_MYSQL_URL=mysql://root:secret@127.0.0.1:53306/navis \
  cargo test -p navis --features mysql

# in Chrome, against the small panel in `e2e/src`; a word of a test's name runs only that test
npm install --prefix e2e --no-package-lock
cargo build -p e2e && node e2e/run.mjs
# and says how much of the panel's script the tests ran
E2E_COVERAGE=1 node e2e/run.mjs

cargo clippy --workspace --tests --features navis/sqlite -- -D warnings
cargo fmt --all --check

# the demo: http://127.0.0.1:8095/admin, sign in as demo@example.com / demo
cd demo
# first time only
cp -n .env.example .env && mkdir -p storage/app
cargo run -- key:generate && cargo run -- migrate && cargo run -- db:seed
cargo run
```

Rust 1.99+ (laravel-rust 0.3 requires it). A full build is heavy; on a machine with little
memory, lower the parallel jobs with `CARGO_BUILD_JOBS`.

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
   What lives in the browser has its test in `e2e/tests`, and its resource in `e2e/src`.
3. A change that shows on screen is checked in the demo in a browser, light and dark theme, with
   the CSP on, and nothing overflows at the compact density or on a narrow window.
4. The pull request says what changed, how it was checked, and what was noticed but left alone.

---
title: Commands
order: 8
---

# Commands

The panel brings console commands of its own, listed under `navis` by `laravel list`:

| Command | What it does |
|---|---|
| `navis:resource Post` | writes a resource of a model, with the input struct its table asks for |
| `navis:page Reports` | writes a page of blocks; with `--dashboard`, the one at the panel's own address |
| `navis:plugin Reviews` | writes a [plugin](plugins.md), a crate of its own |
| `navis:user` | makes a user of the panel. It is there once the panel says how, with [`make_user`](#a-user-of-the-panel) |

Each asks for what it wasn't given. `laravel help navis:resource` shows a command's options. A command
of your application with the same name takes the place of the panel's.

The first two write one new file, `navis:plugin` a new crate, and they print the lines that add it to
the application. They never change or replace a file that exists.

## A resource

```shell
laravel navis:resource Supplier
```

```text
Resource `Suppliers` of the model `Supplier` created at `src/admin/suppliers.rs`.
Left for you to write: `contacts`.
Add to `src/admin/mod.rs`:
pub mod suppliers;
```

The model is named in one or many, in any case: `Supplier`, `suppliers`, `"order line"`. The file
expects it at `crate::models::Supplier`. The fields come from the model's table in the database, so
migrate first:

```rust
use laravel::http::Request;
use laravel::time::civil::Date;
use laravel::validation::{DatabaseRules, Rule, Rules, ValidatesRequest};
use navis::Resource;

use crate::models::Supplier;

#[laravel::input(fills = Supplier)]
pub struct StoreSupplier {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(required, max_length(20))]
    pub code: String,
    #[validate(exists("countries", "id"))]
    pub country_id: i64,
    pub partner_since: Option<Date>,
    // `contacts` (json): add it with the type your form takes.
}

impl ValidatesRequest for StoreSupplier {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        // The record being changed keeps its own value; a new one has no key.
        let key: Option<i64> = request.route_as("key")?;
        Ok(rules.field("code", [Rule::unique(Supplier::code).ignore(key)]))
    }
}

pub struct Suppliers;

#[navis::resource(input = StoreSupplier)]
impl Resource for Suppliers {
    type Model = Supplier;
}
```

| In the table | In the input struct |
|---|---|
| the key, `created_at`, `updated_at`, `deleted_at`, `remember_token` | nothing |
| a column that may be NULL | an `Option` |
| text that may not | `required`, and `max_length(80)` where the column has a length |
| MySQL's `enum('draft','sent')` | `one_of(["draft", "sent"])` |
| MySQL's `unsigned` | `min_value(0)` |
| a foreign key | `exists("countries", "id")` |
| a unique index on one column | the `rules` function above. Without a unique column the struct says `#[validate(anyone)]` instead |
| `password` | a `Password` by the application's password rule, kept when the edit form leaves it empty |
| a type without a field of its own, such as `json` | a comment, for you to write |

From there the file is yours. Some things only you know:

- The types are the table's. Where the model has a type of its own, such as an enum, write that
  type; until then the compiler says which field doesn't fit. SQLite says the least: every whole
  number is an `i64` there, and text may be a `Uuid` or JSON.
- A foreign key is a number until the model's relation is named, `relations(country)`, which makes
  it a [picker](relations.md).
- Everyone who enters the panel may do everything with the resource, until it names a
  [policy](forms.md).

| Option | What it does | Default |
|---|---|---|
| `--path src/shop/admin` | the folder of the file under `src`, or the file itself, `src/shop/admin/makers.rs` | `src/admin` |
| `--table vendors` | the table to read, for a model that names its own | the model's name in many |

Without the table the command writes the resource alone, which lists its records and has no form.

## A page

`laravel navis:page "Sales report"` writes `src/admin/sales_report.rs`, a
[page of your own](pages.md) to fill with blocks:

```rust
#[navis::page]
pub async fn sales_report(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Sales report").add(Text::new("Nothing here yet.")))
}
```

`laravel navis:page --dashboard` writes the [dashboard](pages.md#the-dashboard), which starts with the
shortcuts the panel shows there anyway. It takes `--path` as `navis:resource` does.

## A plugin

`laravel navis:plugin "Activity log"` writes the crate `navis-activity-log` in `packages/`, with one
page, and prints what to add:

```text
Plugin `ActivityLog` created at `packages/navis-activity-log`.
Add to `[dependencies]` in `Cargo.toml`:
navis-activity-log = { path = "packages/navis-activity-log" }
Add to the panel:
.plugin(navis_activity_log::ActivityLog)
```

`--path crates` puts it in another folder of the application's. What goes in it is in
[Plugins](plugins.md#start-one).

## A user of the panel

The panel can't know what else your users need, so it asks you how one is made:

```rust
Panel::<User>::new().make_user(async |new: NewUser| {
    create!(User {
        name: new.name,
        email: new.email,
        password: new.password,
        is_admin: true,
    })
    .await
})
```

That adds `navis:user`, which asks for a name, an email address and a password, typed twice and not
shown. The password keeps to the application's
`PasswordRule`, and an address that has a user already is asked for again. The closure gets a
`NewUser`: its `email` in lower case, as the sign-in page looks for it, and its `password` a
`laravel::hash::Password`, which a `PasswordHash` column stores hashed.

Make the user one your `can_access_panel` lets in; the command says so when it doesn't.

The command needs a terminal. There is no option for the password, which would stay in the shell's
history, so without a terminal, in CI or in a container's entrypoint, it makes no one, says why and
exits with status `1`. In a running container give it one, `docker exec -it shop ./app navis:user`;
for a user made without anyone there, write a seeder.

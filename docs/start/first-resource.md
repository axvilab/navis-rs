---
title: Your first resource
summary: Show a model in the Navis panel, with a list, a form and validation, in one command, then change what you need.
order: 2
---

# Your first resource

A resource shows one model in the panel: a list of its records, and a form to create and change them.
Here it is the suppliers of a shop.

## The model

An ordinary model with its table, as anywhere in Laravel Rust. Nothing in it is about the panel:

```rust
use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

#[model]
pub struct Supplier {
    pub id: i64,
    pub name: String,
    pub email: Option<String>,
    pub credit_limit_cents: i64,
    pub partner_since: Option<Date>,
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
```

Its table, in the migration that `laravel make:migration create_suppliers_table` begins:

```rust
table.id();
table.string("name");
table.string("email").nullable();
table.big_integer("credit_limit_cents");
table.date("partner_since").nullable();
table.boolean("is_active");
table.timestamps();
```

## Write the resource

Run the migrations first, as the command reads the table:

```shell
laravel migrate
laravel navis:resource Supplier
```

It writes `src/admin/suppliers.rs` and prints the lines that add the file to your application:

```rust
#[laravel::input(fills = Supplier)]
#[validate(anyone)]
pub struct StoreSupplier {
    #[validate(required)]
    pub name: String,
    pub email: Option<String>,
    pub credit_limit_cents: i64,
    pub partner_since: Option<Date>,
    pub is_active: bool,
}

pub struct Suppliers;

#[navis::resource(input = StoreSupplier)]
impl Resource for Suppliers {
    type Model = Supplier;
}
```

That is all the panel needs. "Suppliers" is in the menu, with a list that sorts and searches, and a form
with a field for each line of `StoreSupplier`.

There are two parts, and you will meet them everywhere:

- **The input struct** is what the form sends. Its types choose the fields, and its rules check them:
  the panel writes nothing past it.
- **The resource** is how the model looks in the panel.

## Check what is typed

Rules go on the input struct, the same ones your own routes use:

```rust
#[validate(required, max_length(80))]
pub name: String,
#[validate(email)]
pub email: Option<String>,
#[validate(min_value(0))]
pub credit_limit_cents: i64,
```

## Choose the columns

Without a `table` the list shows every column; `updated_at` waits hidden behind the "Columns" button. Name the ones you want, in your order:

```rust
fn table(table: Table<Supplier>) -> Table<Supplier> {
    table
        .column(Supplier::name)
        .searchable()
        .sortable()
        .column(Supplier::email)
        .copyable()
        .column(Supplier::credit_limit_cents)
        .label("Credit limit")
        .money_minor(Currency::USD)
        .sortable()
        .column(Supplier::partner_since)
        .column(Supplier::is_active)
        .label("Active")
        .filter(Supplier::is_active)
}
```

![The list of suppliers with their credit limits as money and a filter](images/suppliers-light.png)

A method after a column is about that column, up to the next `.column(..)`. `Supplier::name` is the
model's own column, so a misspelt name doesn't compile.

## Arrange the form

The form works the same way:

```rust
fn form(form: Form<Supplier>) -> Form<Supplier> {
    form.field(Supplier::name)
        .field(Supplier::email)
        .field(Supplier::credit_limit_cents)
        .label("Credit limit")
        .money_minor(Currency::USD)
        .field(Supplier::partner_since)
        .field(Supplier::is_active)
        .label("Active")
}
```

![The form of a supplier, the credit limit typed as an amount in dollars](images/supplier-form-light.png)

The credit limit is kept in cents and typed in dollars.

## Give it an icon

```rust
const ICON: Icon = Icon::Truck;
```

## Where to go next

- [All fields](../fields/index.md): what a form can ask and which type draws it.
- [The table](../table/columns.md): columns, filters, tabs and totals.
- [The form](../form/layout.md): sections, steps and what happens on save.
- [Relations](../relations.md): records that belong to each other.
- [How a panel is put together](panel.md): the menu, pages of your own, and who may do what. Until a
  resource has a policy, everyone who enters the panel may do everything with it.

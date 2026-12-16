---
title: Checking and saving
summary: Validation rules, starting values, your own code on save and where a Navis form goes afterwards.
order: 2
---

# Checking and saving

A form saves through its input struct, so nothing to do with the panel decides what is allowed: the rules are the
framework's, and only the struct's fields can be written.

```rust
#[laravel::input(fills = Shipment)]
#[validate(anyone)]
pub struct StoreShipment {
    #[validate(required, max_length(20))]
    pub number: String,
    pub supplier_id: i64,
    pub status: ShipmentStatus,
    // …
}
```

A message shows under its field, and everything typed stays. `#[validate(anyone)]` says the struct itself turns
nobody away; who may save is up to [the policy](../start/panel.md#who-may-do-what).

## Starting values

`create` fills the form for a new record:

```rust
async fn create(_cx: PageContext<User>) -> navis::Result<impl Serialize> {
    Ok(serde_json::json!({ "status": "packing", "crates": 1 }))
}
```

A field it doesn't name starts empty. `edit` does the same for a record's form.

## Your own code on save

Without it the panel writes the input to the model. `store` runs in place of that for a new record, here to note who
made it:

```rust
async fn store(
    cx: PageContext<User>,
    _input: &StoreShipment,
    create: CreateBuilder<Shipment>,
) -> navis::Result<Shipment> {
    create.set(Shipment::user_id, cx.user().id).await
}
```

`create` already holds what the form sent. `update` and `destroy` are there for the other two. Each runs in a
transaction, so when it fails nothing is saved.

Put here only what needs the request, such as the signed-in user. What must hold for every write, from the panel or not,
belongs to the model's hooks and events, which run here too.

## After saving

The form goes back to where it was opened. A form can lead elsewhere:

```rust
form.after_create(AfterSave::View)
```

`AfterSave::View` is the record's page and `AfterSave::Edit` its form.

## Different fields for new and existing records

`.only_on_create()`, `.disabled_on_edit()` and others are in
[Settings every field has](../fields/settings.md#set-once). When the two forms have little in common, give `store` and
`update` input structs of their own: each form then has its struct's fields.

---
title: Installation
summary: Add the Navis admin panel to a Laravel Rust application, say who may enter it and make the first user.
order: 1
---

# Installation

Navis is an admin panel for Laravel Rust: you describe your models, and it serves their lists, forms
and actions. This page adds it to an application and ends with you signed in.

You need an application on Laravel Rust 0.4 with a `users` table, such as the one `laravel new` makes.
There is nothing to build on the front end: Navis brings its own pages, styles and script.

## Add the crate

In `Cargo.toml`, with the database your application uses: `sqlite`, `postgres` or `mysql`.

```toml
navis = { version = "0.10", features = ["postgres"] }
```

## Say who may enter

Navis has no table of users of its own. It signs in your `User`, who must say their name, their email
address and whether the panel is for them. In `src/models/user.rs`:

```rust
impl PanelUser for User {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn email(&self) -> String {
        self.email.clone()
    }

    fn can_access_panel(&self) -> bool {
        self.email.ends_with("@example.com")
    }
}
```

Nobody gets in by default, so write the rule you need: a domain, as here, or a column such as
`is_admin`.

## Add the panel

The panel is a service provider. In `src/app.rs`, beside `.with_auth(..)`:

```rust
.with_providers(|providers| {
    providers.add(
        Panel::<User>::new()
            .make_user(async |new: NewUser| {
                create!(User {
                    name: new.name,
                    email: new.email,
                    password: new.password,
                })
                .await
            })
            // …
```

`make_user` says how a user is saved, and gives you the command below. The imports are
`navis::{NewUser, Panel}` and `laravel::model::create`.

## Make the first user

```shell
laravel migrate
laravel navis:user
```

The command asks for a name, an email address and a password. Use an address your
`can_access_panel` lets in; the command says so when it doesn't.

## Sign in

Start the application with `laravel dev` and open `/admin`.

![The sign-in page with an email address, a password and "Remember me"](images/sign-in-light.png)

The panel is empty until you [describe a model](first-resource.md).

## When something goes wrong

- **"These credentials do not match our records."** The password is wrong, or `can_access_panel`
  answers `false` for this user: the page says the same for both, so it doesn't tell which accounts
  exist.
- **`navis:user` isn't among the commands.** The panel has no `make_user`.
- **Every page of the panel answers 500.** Run `laravel migrate`: a table is missing. The reason is in the
  application's log.

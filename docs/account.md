# The user's account

What a panel's users do with their own account: get a new password when they forgot theirs, verify
their email address, turn on two-factor authentication (2FA), and keep their details and password
on a profile page.

```rust
fn panel() -> Panel<User> {
    Panel::<User>::new()
        .password_reset()
        .email_verification()
        .profile(|user: &User| {
            InputForm::new()
                .run(update_profile)
                .fill(user)
                .field(UpdateProfile::name)
                .field(UpdateProfile::email)
                .field(UpdateProfile::current_password)
                .helper("Needed to change your email.")
        })
}
```

> **Using `.email_verification()`?** The framework won't start ("verification links need a
> page to open") until the application marks a handler of its own
> `#[laravel::auth::page(verify_email)]`. Add the small one in
> [A verified email address](#a-verified-email-address) and its route
> `route.get("/verify-email/{id}/{hash}", verify_email)`.

The profile page is there by default; the others are turned on by name. Every page works
without JavaScript, keeps the panel's Content-Security-Policy, and speaks the user's language,
the mail included.

## A note on the sign-in page

`.login_note("This is a test server. Ask Ann for an account.")` puts a note above the sign-in
form. Everyone who opens the page reads it, so no password belongs there. `.translations(..)`
words it in other languages by its English text, as it does the panel's own words.

## Two-factor authentication (2FA)

With `.two_factor()` users can turn on an authenticator app in their profile, and signing in then asks
for a code from it after the password. Laravel Rust makes and checks the codes, so the user type
needs its field:

```rust
#[serde(skip)]
pub two_factor: Option<Encrypted<TwoFactorCredentials>>,
```

with `use laravel::auth::TwoFactorCredentials` and `use laravel::crypt::Encrypted`, and the users
table its column, in a migration:

```rust
tx.schema()
    .alter("users", |table| {
        table.text("two_factor").nullable();
    })
    .await
```

Then add it to the panel, and let the framework find the panel's page for the code:

```rust
Application::configure()
    .with_auth(|auth, _| {
        auth.session::<Users<User>>().discover("navis");
    })
    .with_providers(|providers| {
        providers.add(Panel::<User>::new().two_factor());
    })
```

In their profile a user gives their password, scans a QR code or types its key into the app, and
confirms it with the first code. The panel then shows eight recovery codes, once. Making new ones or
turning it off takes the password too. Whenever it is turned on or off, the user's other devices are
signed out.

At sign-in the panel asks for the code after the password, and a recovery code works in its place,
once. Until the code is right the user is still a guest and no page of the panel opens. After ten
minutes they start again with the password. An account can try five codes a minute. "Remember me"
works as before, so a remembered device isn't asked again.

The framework has one page for the code, so the application's own sign-in sends its users to the
panel's page too. If your application already has such a page, marked
`#[laravel::auth::page(two_factor_challenge)]`, keep it and leave out `.two_factor()` and
`.discover("navis")`: the panel sends its users there.

A user who has lost both the phone and the recovery codes needs your help. Once you're sure who is
asking, set their `two_factor` column to null. They sign in with the password and set it up again.

## A forgotten password

`.password_reset()` puts "Forgot your password?" under the sign-in form. It leads to a page
that asks for the email address and mails a link to a page that chooses a new password. The
link works for 60 minutes and once; once the password is changed, every device the user was
signed in on is signed out, and the user signs in again with the new one.

- The page answers the same for every address, and takes as long, so it doesn't tell who has
  an account. Only users who may enter the panel (`can_access_panel`) get the mail.
- An address may ask twice a minute, and try five new passwords a minute. A user who asks
  again within a minute of the last link gets no second mail.
- The mail is queued: the application needs a mailer (`MAIL_MAILER`) and a queue worker, or
  `QUEUE_CONNECTION=sync`. With the `log` mailer the link goes to the log, and the panel says
  so in a warning at start.
- The user is found by the column they sign in with, their email. The link and the
  framework's own reset links share one token per user: a new one of either replaces the
  other.

## A verified email address

`.email_verification()` lets into the panel only users who have verified their address.
Anyone else sees a page that mails them a link and offers another and signing out; the link
works for 60 minutes and only for the address it was sent to. A guest who opens it signs in
first and comes back to it.

The user type derives the framework's `MustVerifyEmail`, with a column for when the address
was verified; without the derive `.email_verification()` doesn't compile:

```rust
#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
}
```

The framework asks an application whose users verify their address to mark the page its own
verification links open, and doesn't start without it. The panel's links go to the panel, so
an application that has no such page of its own marks a small one:

```rust
#[laravel::auth::page(verify_email)]
pub async fn verify_email(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    verification.verify().await?;
    Ok(Redirect::to("/admin"))
}
```

with its route, `route.get("/verify-email/{id}/{hash}", verify_email)`.

The first visit to the page sends a link; after that the user asks for a new one, up to six a
minute.

## The profile page

The profile page is first in the user menu. Its sections:

- **Details**: the user's name and email to read, or the application's form of them.
- **Password**: the current password, the new one and the new one again. The other devices
  are signed out; this one stays signed in.
- **Two-factor authentication (2FA)**, with `.two_factor()`: turns it on and off.
- **Other devices**: the current password signs the user out in every other browser and on
  every other device.

A user without a password, such as one who signs in through another site, sees only the
details. After five wrong current passwords in a minute the forms that ask for it wait.

The details are the application's to save: `.profile(..)` takes a function that builds the
form for the signed-in user, as a page builds an [`InputForm`](pages.md#a-form-on-a-page), with
its handler:

```rust
#[laravel::input]
#[validate(authenticated)]
#[derive(navis::Fields)]
pub struct UpdateProfile {
    #[validate(required, max_length(255))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, unique(User::email, ignore = user))]
    email: String,
    #[validate(required, current_password)]
    current_password: Password,
}

async fn update_profile(cx: PageContext<User>, input: UpdateProfile) -> navis::Result<Done> {
    let mut user = cx.user().clone();
    update!(user {
        name: input.name,
        email: input.email
    })
    .await?;
    Ok(Done::notice("Profile saved."))
}
```

When the form has an `email` field and its handler saves a new address, the panel mails a
word of it to the old one. A form that asks for `current_password` counts toward the same
limit as the panel's own.

`.without_profile()` takes the page and its menu item away, for a panel whose accounts are kept
elsewhere.

## The mail

| Mail | Sent | View |
|---|---|---|
| `navis::auth::ResetLinkEmail` | a reset link was asked for | `navis::mail.reset-link` |
| `navis::auth::VerifyEmail` | the verification page, or "Send a new link" | `navis::mail.verify-email` |
| `navis::auth::EmailChanged` | the details' form saved a new address; to the old one | `navis::mail.email-changed` |

Each is written in the language of the user who asked, with the panel's brand, in the
framework's mail layout. A test reads them with `mail::fake()`:
`mail.queued::<ResetLinkEmail>()[0].mailable().url`.

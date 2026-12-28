//! The user's own account: a forgotten password, a verified email address and the profile page.
//!
//! ```ignore
//! Panel::<User>::new()
//!     .password_reset()                    // "Forgot your password?" on the sign-in page
//!     .email_verification()                // only a verified address enters the panel
//!     .two_factor()                        // a code from the user's phone after the password
//!     .profile(|user: &User| {             // name and email, through the app's own input
//!         InputForm::new().run(update_profile).fill(user)
//!     })
//! ```
//!
//! The profile page is on by default, with the user's name and email to read, a form that
//! changes the password and one that signs out every other device;
//! [`without_profile`](crate::Panel::without_profile) takes it away.
//!
//! The mail the panel sends goes through the application's mailer and queue, in the language of
//! the user who asked for it: [`ResetLinkEmail`], [`VerifyEmail`] and [`EmailChanged`]. Their
//! views are `navis::mail.reset-link`, `navis::mail.verify-email` and `navis::mail.email-changed`.

use std::any::Any;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use laravel::auth::{Auth, MustVerifyEmail};
use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::hash::Password;
use laravel::mail::{Mailable, Message};
use laravel::view::view;

pub use crate::two_factor::HasSecondFactor;

use crate::block::{Block, Detail, Grid, Section, Text};
use crate::i18n::I18n;
use crate::{Columns, Done, InputField, InputForm, Length, Page, PanelUser, Width};

/// How long a link of the panel's mail works: a reset link, as the framework keeps its token,
/// and a verification link.
pub(crate) const LINK_LIFETIME: Duration = Duration::from_secs(60 * 60);

/// A type of user whose email address the panel can verify: one that derives the framework's
/// `MustVerifyEmail`. [`Panel::email_verification`](crate::Panel::email_verification) asks for
/// it.
#[diagnostic::on_unimplemented(
    message = "the panel can't verify the email address of `{Self}`",
    label = "doesn't derive `MustVerifyEmail`",
    note = "add `#[derive(laravel::auth::MustVerifyEmail)]` to the user type, with an `email_verified_at` field \
            (an `Option` of a timestamp, or a `bool`), and a column for it in the users table"
)]
pub trait VerifiesEmail: MustVerifyEmail {}

#[diagnostic::do_not_recommend]
impl<U: MustVerifyEmail> VerifiesEmail for U {}

/// What the panel does with a user's email address once it verifies them, written for the
/// panel's type of user where it is known to verify, and kept without its type.
#[derive(Clone, Copy)]
pub(crate) struct Verification {
    /// Whether the user has verified their address.
    pub verified: fn(&dyn Any) -> bool,
    /// The address a verification link goes to.
    pub address: fn(&dyn Any) -> Option<String>,
    /// Checks the link the request opened, and marks the signed-in user's address verified.
    pub verify: Verify,
}

/// Checks a verification link, from the request's parts.
pub(crate) type Verify = fn(Parts) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send>>;

impl Verification {
    /// Verification for users of type `U`.
    pub(crate) fn of<U: PanelUser + MustVerifyEmail>() -> Self {
        Self {
            verified: |user| user.downcast_ref::<U>().is_some_and(U::has_verified_email),
            address: |user| {
                user.downcast_ref::<U>()
                    .map(|user| user.email_for_verification().to_owned())
            },
            verify: |mut parts| {
                Box::pin(async move {
                    let verification =
                        laravel::auth::EmailVerification::<U>::from_request_parts(&mut parts, &()).await?;
                    verification.verify().await.map(drop)
                })
            },
        }
    }
}

/// The `{hash}` of a verification link: the SHA-1 of the address in hex, as the framework's
/// `EmailVerification::verify` checks it.
pub(crate) fn address_hash(address: &str) -> String {
    use sha1::Digest;
    hex::encode(sha1::Sha1::digest(address.as_bytes()))
}

/// The form of the user's details on the profile page, the application's, for a user of the
/// panel's type.
pub(crate) type DetailsForm = Arc<dyn Fn(&dyn Any) -> Option<Block> + Send + Sync>;

/// The profile page of `user`: their details, the application's form of them or to read, and,
/// for a user with a password, a form that changes it, their second factor where the panel has one,
/// and a form that signs out other devices.
pub(crate) fn profile_page<U: PanelUser>(
    details: Option<&DetailsForm>,
    second_factor: Option<Block>,
    user: &U,
) -> Page {
    let form = details.and_then(|form| form(user));
    let details = match form {
        Some(form) => form,
        None => Grid::new(Columns::Two)
            .add(Detail::new("Full name", Text::new(user.name())))
            .add(Detail::new("Email", Text::new(user.email())))
            .into(),
    };
    // Forms of one column read best narrow.
    let mut page = Page::new("Profile")
        .width(Width::exact(Length::rem(48.0)))
        .add(Section::new("Details").add(details));
    if user.auth_password().is_none() {
        return page;
    }
    page = page.add(
        Section::new("Password")
            .description("Other devices are signed out when it changes.")
            .add(
                InputForm::<ChangePassword>::new()
                    .run(change_password::<U>)
                    .named("change-password")
                    .columns(Columns::One)
                    .field(ChangePassword::current_password)
                    .field(ChangePassword::password)
                    .label("New password")
                    .field(ChangePassword::password_confirmation)
                    .label("Confirm password")
                    .submit_label("Change password"),
            ),
    );
    if let Some(second_factor) = second_factor {
        page = page.add(second_factor);
    }
    page.add(
        Section::new("Other devices")
            .description("Signs you out in every other browser and on every other device. You stay signed in here.")
            .add(
                InputForm::<SignOutOtherDevices>::new()
                    .run(sign_out_other_devices::<U>)
                    .named("sign-out-other-devices")
                    .columns(Columns::One)
                    .field(SignOutOtherDevices::current_password)
                    .submit_label("Sign out other devices"),
            ),
    )
}

/// What the profile page's password form sends.
#[laravel::input]
#[validate(authenticated)]
pub struct ChangePassword {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, password, confirmed)]
    password: Password,
    #[validate(required)]
    password_confirmation: Password,
}

#[allow(non_upper_case_globals, reason = "a field is named as the struct names it")]
impl ChangePassword {
    /// The password the user has now.
    pub const current_password: InputField<Self, Password> = InputField::new("current_password");
    /// The new password.
    pub const password: InputField<Self, Password> = InputField::new("password");
    /// The new password again.
    pub const password_confirmation: InputField<Self, Password> = InputField::new("password_confirmation");
}

/// What the profile page's form that signs out the other devices sends.
#[laravel::input]
#[validate(authenticated)]
pub struct SignOutOtherDevices {
    #[validate(required, current_password)]
    current_password: Password,
}

#[allow(non_upper_case_globals, reason = "a field is named as the struct names it")]
impl SignOutOtherDevices {
    /// The password the user has now.
    pub const current_password: InputField<Self, Password> = InputField::new("current_password");
}

/// Stores the new password. This device stays signed in; the others are signed out.
async fn change_password<U: PanelUser>(auth: Auth<U>, input: ChangePassword) -> laravel::Result<Done> {
    auth.update_password(&input.password).await?;
    Ok(Done::notice("Your password is changed."))
}

/// Stores the same password again: the sessions and remember cookies of the other devices stop
/// working, as they would after a new one.
async fn sign_out_other_devices<U: PanelUser>(auth: Auth<U>, input: SignOutOtherDevices) -> laravel::Result<Done> {
    auth.update_password(&input.current_password).await?;
    Ok(Done::notice("You are signed out on every other device."))
}

/// What a mail of the panel says, in the language of the user it goes to.
#[derive(Clone)]
pub(crate) struct Wording {
    pub lang: String,
    pub brand: String,
    pub i18n: Arc<I18n>,
}

impl Wording {
    fn text(&self, text: &str) -> String {
        self.i18n.get(&self.lang, text, &[])
    }
}

/// The mail with a link to choose a new password, queued when someone asks for one on the
/// panel's "Forgot your password?" page.
#[derive(Clone)]
pub struct ResetLinkEmail {
    /// The address of the panel's reset page, with the token and the email address.
    pub url: String,
    /// The token the link holds.
    pub token: String,
    pub(crate) wording: Wording,
}

impl Mailable for ResetLinkEmail {
    fn build(&self) -> laravel::Result<Message> {
        let wording = &self.wording;
        Ok(Message::new().subject(wording.text("Reset your password")).view(view(
            "navis::mail.reset-link",
            serde_json::json!({
                "url": self.url,
                "minutes": LINK_LIFETIME.as_secs() / 60,
                "lang": wording.lang,
                "brand": wording.brand,
            }),
        )))
    }
}

/// The mail with a link that verifies the user's email address.
#[derive(Clone)]
pub struct VerifyEmail {
    /// The signed address that verifies it.
    pub url: String,
    pub(crate) wording: Wording,
}

impl Mailable for VerifyEmail {
    fn build(&self) -> laravel::Result<Message> {
        let wording = &self.wording;
        Ok(Message::new()
            .subject(wording.text("Verify your email address"))
            .view(view(
                "navis::mail.verify-email",
                serde_json::json!({
                    "url": self.url,
                    "minutes": LINK_LIFETIME.as_secs() / 60,
                    "lang": wording.lang,
                    "brand": wording.brand,
                }),
            )))
    }
}

/// The mail to the old address when the profile's form changes the user's email.
#[derive(Clone)]
pub struct EmailChanged {
    /// The new address.
    pub new: String,
    pub(crate) wording: Wording,
}

impl Mailable for EmailChanged {
    fn build(&self) -> laravel::Result<Message> {
        let wording = &self.wording;
        Ok(Message::new()
            .subject(wording.text("Your email address was changed"))
            .view(view(
                "navis::mail.email-changed",
                serde_json::json!({
                    "new": self.new,
                    "lang": wording.lang,
                    "brand": wording.brand,
                }),
            )))
    }
}

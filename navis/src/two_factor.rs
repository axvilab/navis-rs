//! A second factor for the panel's users: the page that asks for a code after the password, and the
//! section of the profile page that turns it on and off. Codes, keys and recovery codes are the
//! framework's own; here is what the panel shows of them.

use std::future::Future;
use std::pin::Pin;

use laravel::auth::{TwoFactor, TwoFactorAuthenticatable};
use laravel::axum::extract::{FromRequestParts, Request};
use laravel::axum::http::request::Parts;
use laravel::hash::Password;
use laravel::http::Response;
use laravel::prelude::Inject;
use laravel::session::Session;
use serde_json::Value;

use crate::block::{Badge, Block, Callout, Detail, Section, Text};
use crate::look::Look;
use crate::page::{ErasedPage, SubmitHandler};
use crate::panel::State;
use crate::{Color, Columns, Done, Icon, InputField, InputForm, PageContext, PanelUser};

/// Set for the page after the one that made recovery codes: they are shown there, once.
const NEW_CODES_KEY: &str = "navis.new-recovery-codes";

/// A type of user who can have a second factor: one whose `Authenticatable` found a `two_factor`
/// field. [`Panel::two_factor`](crate::Panel::two_factor) asks for it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't have a second factor",
    label = "has no `two_factor` field",
    note = "add `#[serde(skip)] pub two_factor: Option<Encrypted<TwoFactorCredentials>>` to the user type, \
            and a nullable `two_factor` text column to the users table"
)]
pub trait HasSecondFactor: TwoFactorAuthenticatable {}

#[diagnostic::do_not_recommend]
impl<U: TwoFactorAuthenticatable> HasSecondFactor for U {}

type Later<T> = Pin<Box<dyn Future<Output = laravel::Result<T>> + Send>>;

/// What the panel does with a user's second factor, written for the panel's type of user where it
/// is known to have one, and kept without its type.
#[derive(Clone, Copy)]
pub(crate) struct SecondFactor {
    /// The section of the profile page.
    pub section: fn(Parts) -> Later<Block>,
    /// The page that asks for the code.
    pub ask: Answer,
    /// Checks the code it sends and signs the user in.
    pub sign_in: Answer,
}

/// A handler of the panel for its type of user.
type Answer = fn(Inject<State>, Request) -> Later<Response>;

impl SecondFactor {
    /// The second factor of users of type `U`.
    pub(crate) fn of<U: PanelUser + TwoFactorAuthenticatable>() -> Self {
        Self {
            section: |parts| Box::pin(section::<U>(parts)),
            ask: |state, request| Box::pin(crate::routes::ask_for_code::<U>(state, request)),
            sign_in: |state, request| Box::pin(crate::routes::sign_in_with_code::<U>(state, request)),
        }
    }
}

/// The section of the profile page: off, being set up, or on.
async fn section<U: PanelUser + TwoFactorAuthenticatable>(mut parts: Parts) -> laravel::Result<Block> {
    let cx: PageContext<U> = ErasedPage::of(&parts)?.typed::<U>()?;
    let session = parts.extensions.get::<Session>().cloned();
    let kept = |key: &str| session.as_ref().and_then(|session| session.get::<Value>(key));
    let two_factor = TwoFactor::<U>::from_request_parts(&mut parts, &()).await?;
    let section = Section::new("Two-factor authentication (2FA)")
        .description("After the password, signing in asks for a code from an app on your phone.")
        .icon(Icon::ShieldCheck);
    let section = if let Some(credentials) = cx.user().two_factor() {
        let section = section.actions([Badge::new(cx.text("On")).color(Color::Success).dot()]);
        let codes = credentials.recovery_codes();
        if kept(NEW_CODES_KEY).is_some() {
            new_codes(section, codes)
        } else {
            turned_on::<U>(section, &cx, codes.len(), &kept("errors").unwrap_or_default())
        }
    } else if let Some(setup) = two_factor.pending()? {
        being_set_up::<U>(section, &cx, setup.secret(), setup.qr_code_svg()?)
    } else {
        section
            .actions([Badge::new(cx.text("Off")).color(Color::Neutral).dot()])
            .add(confirmed("two-factor-set-up", "Set up", set_up::<U>))
    };
    Ok(section.into())
}

/// The key as a QR code and in letters, and beside it a form for the first code.
fn being_set_up<U: PanelUser + TwoFactorAuthenticatable>(
    section: Section,
    cx: &PageContext<U>,
    key: &str,
    qr_code: String,
) -> Section {
    let steps = [
        Text::new(cx.text("Scan this with an authenticator app, then enter the code the app shows.")).into(),
        InputForm::<FirstCode>::new()
            .run(turn_on::<U>)
            .named("two-factor-turn-on")
            .columns(Columns::One)
            .field(FirstCode::code)
            .label("Code from the app")
            .submit_label("Turn on")
            .into(),
        Detail::new(
            "Can't scan it? Enter this key in the app",
            Text::new(key).mono().copyable(),
        )
        .into(),
    ];
    section.add(Block::qr_code(qr_code, steps)).add(
        InputForm::<CancelSetUp>::new()
            .run(cancel_set_up::<U>)
            .named("two-factor-cancel")
            .submit_label("Cancel")
            .submit_look(Look::Outline),
    )
}

/// The recovery codes right after they were made, alone, so they are saved first.
fn new_codes(section: Section, codes: &[String]) -> Section {
    section
        .add(
            Callout::new("Save your recovery codes now")
                .description("Without your phone, each of them signs you in once. They won't be shown again.")
                .color(Color::Warning),
        )
        .add(Block::recovery_codes(codes))
}

/// How many recovery codes are left, and, folded, the forms that make new ones and turn the second
/// factor off. One that came back with a wrong password is open.
fn turned_on<U: PanelUser + TwoFactorAuthenticatable>(
    section: Section,
    cx: &PageContext<U>,
    codes_left: usize,
    errors: &Value,
) -> Section {
    let left = format!("{}: {codes_left}", cx.text("Recovery codes left"));
    let folded = |heading: &str, name: &str, form: Block| {
        let part = Section::new(heading).compact().secondary().add(form);
        if errors.get(name).is_some() {
            part.collapsible()
        } else {
            part.collapsed()
        }
    };
    let (new, off) = ("two-factor-new-codes", "two-factor-turn-off");
    section
        .add(
            folded(
                "Make new recovery codes",
                new,
                confirmed(new, "Make new recovery codes", make_new_codes::<U>),
            )
            .actions([Badge::new(left).color(if codes_left < 3 {
                Color::Warning
            } else {
                Color::Neutral
            })]),
        )
        .add(folded("Turn off", off, confirmed(off, "Turn off", turn_off::<U>)))
}

/// A form of the current password alone, which runs `handler` once it is right.
fn confirmed<F, Args>(name: &str, label: &str, handler: F) -> Block
where
    F: SubmitHandler<Args, Input = ConfirmPassword> + Clone + Sync,
{
    InputForm::<ConfirmPassword>::new()
        .run(handler)
        .named(name)
        .columns(Columns::One)
        .field(ConfirmPassword::current_password)
        .submit_label(label)
        .into()
}

/// What a form that asks for the current password sends, so an open session alone changes nothing.
#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmPassword {
    #[validate(required, current_password)]
    current_password: Password,
}

#[allow(non_upper_case_globals, reason = "a field is named as the struct names it")]
impl ConfirmPassword {
    /// The password the user has now.
    pub const current_password: InputField<Self, Password> = InputField::new("current_password");
}

/// What the form that turns the second factor on sends.
#[laravel::input]
#[validate(authenticated)]
pub struct FirstCode {
    #[validate(required)]
    code: Password,
}

#[allow(non_upper_case_globals, reason = "a field is named as the struct names it")]
impl FirstCode {
    /// The code the app shows.
    pub const code: InputField<Self, Password> = InputField::new("code");
}

/// What the button that gives up setting it up sends: nothing.
#[laravel::input]
#[validate(authenticated)]
pub struct CancelSetUp {}

/// The session of the request a form's handler answers.
struct OwnSession(Session);

impl<S: Send + Sync> FromRequestParts<S> for OwnSession {
    type Rejection = laravel::Error;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> laravel::Result<Self> {
        let session = parts.extensions.get::<Session>().cloned();
        session.map(Self).ok_or_else(|| laravel::abort(500))
    }
}

/// Makes a key and keeps it in the session until a code of it is right.
async fn set_up<U: PanelUser + TwoFactorAuthenticatable>(
    two_factor: TwoFactor<U>,
    _: ConfirmPassword,
) -> laravel::Result<Done> {
    two_factor.enable().await?;
    Ok(Done::default())
}

/// Turns the second factor on once a code of the new key is right. Other devices are signed out.
async fn turn_on<U: PanelUser + TwoFactorAuthenticatable>(
    two_factor: TwoFactor<U>,
    session: OwnSession,
    input: FirstCode,
) -> laravel::Result<Done> {
    two_factor.confirm(&input.code).await?;
    session.0.flash(NEW_CODES_KEY, true);
    Ok(Done::notice("Two-factor authentication is on."))
}

/// Forgets the key that was being set up. A second factor that is on stays on: turning it off
/// takes the password.
async fn cancel_set_up<U: PanelUser + TwoFactorAuthenticatable>(
    cx: PageContext<U>,
    two_factor: TwoFactor<U>,
    _: CancelSetUp,
) -> laravel::Result<Done> {
    if !cx.user().has_two_factor() {
        two_factor.disable().await?;
    }
    Ok(Done::default())
}

/// Makes eight new recovery codes; the old ones stop working.
async fn make_new_codes<U: PanelUser + TwoFactorAuthenticatable>(
    two_factor: TwoFactor<U>,
    session: OwnSession,
    _: ConfirmPassword,
) -> laravel::Result<Done> {
    two_factor.regenerate_recovery_codes().await?;
    session.0.flash(NEW_CODES_KEY, true);
    Ok(Done::notice(
        "You have new recovery codes. The old ones no longer work.",
    ))
}

/// Turns the second factor off. Other devices are signed out.
async fn turn_off<U: PanelUser + TwoFactorAuthenticatable>(
    two_factor: TwoFactor<U>,
    _: ConfirmPassword,
) -> laravel::Result<Done> {
    two_factor.disable().await?;
    Ok(Done::notice("Two-factor authentication is off."))
}

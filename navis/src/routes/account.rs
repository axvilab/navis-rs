//! The user's own account: a forgotten password, verifying the email address, the profile page.

use std::time::{Duration, Instant};

use laravel::auth::{Passwords, TwoFactor, TwoFactorAuthenticatable};
use laravel::axum::extract::FromRequestParts;
use laravel::mail::Address;
use laravel::rate_limit::Limit;

use laravel::http::Next;

use super::session::INTENDED_KEY;
use super::*;
use crate::auth::{EmailChanged, LINK_LIFETIME, ResetLinkEmail, VerifyEmail, Wording};
use crate::block::Block;
use crate::look::Look;
use crate::{InputField, InputForm};

/// What a page before the panel says once something is done, such as "a link is on its way",
/// kept in the session for the page after the redirect: `{color, text}`.
pub(crate) const STATUS_KEY: &str = "navis.status";

/// Whether this session was sent a verification link already, on its first visit to the page
/// that asks for one.
const VERIFICATION_SENT_KEY: &str = "navis.verification-sent";

/// How long the answer to "send me a reset link" takes at least, whether the address has an
/// account or not, so the time doesn't tell either.
const RESET_REQUEST_TAKES: Duration = Duration::from_millis(300);

/// Requests for a reset link one address may make a minute.
const FORGOT_PASSWORD: Limit = Limit::per_minute(2);
/// New passwords one address may try to set a minute.
const RESET_PASSWORD: Limit = Limit::per_minute(5);
/// New verification links one user may ask for a minute.
const VERIFICATION_RESEND: Limit = Limit::per_minute(6);
/// Verification links one address may open a minute.
const VERIFICATION_VERIFY: Limit = Limit::per_minute(6);
/// Wrong current passwords one user may give on the profile page a minute.
const CURRENT_PASSWORD: Limit = Limit::per_minute(5);

/// What the "Forgot your password?" page sends.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct ForgotPassword {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
}

#[allow(non_upper_case_globals, reason = "a field is named as the struct names it")]
impl ForgotPassword {
    const email: InputField<Self, String> = InputField::new("email");
}

/// What the page that chooses a new password sends; the token is in its address.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct ResetPassword {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
    #[validate(required)]
    password_confirmation: Password,
}

#[allow(non_upper_case_globals, reason = "a field is named as the struct names it")]
impl ResetPassword {
    const email: InputField<Self, String> = InputField::new("email");
    const password: InputField<Self, Password> = InputField::new("password");
    const password_confirmation: InputField<Self, Password> = InputField::new("password_confirmation");
}

/// A form that sends nothing but its button: asking for a new verification link, signing out.
#[derive(serde::Deserialize)]
struct NothingSent {}

/// A page before the panel, in the sign-in page's card: its title, a line of status kept for
/// it in the session, and its blocks, whose forms are drawn with what was wrong with them.
fn card<U: PanelUser>(
    state: &State,
    request: &Request,
    title: &str,
    blocks: Vec<Block>,
) -> laravel::Result<laravel::view::View> {
    card_with_icon::<U>(state, request, title, None, blocks)
}

/// [`card`] with an icon over its title.
fn card_with_icon<U: PanelUser>(
    state: &State,
    request: &Request,
    title: &str,
    icon: Option<&str>,
    mut blocks: Vec<Block>,
) -> laravel::Result<laravel::view::View> {
    let lang = shell::language(&state.0, request);
    let names = crate::i18n::Names {
        i18n: &state.0.i18n,
        lang: &lang,
    };
    let title = names.text(title);
    let visitor = Visitor::<U>::guest(&lang, shell::look(&state.0, request));
    let mut data = shell::context(
        &state.0,
        &visitor,
        &Page {
            title: title.clone(),
            current: "/login",
        },
    );
    let session = request.session()?;
    let flashed = crate::block::Flashed {
        errors: session.get::<Value>("errors"),
        sent: None,
    };
    Block::draw_forms(&mut blocks, request.path(), &names, &state.0.timezone, 1, &flashed);
    let mut nodes = serde_json::to_value(&blocks)?;
    crate::block::translate_captions(&mut nodes, &names);
    data["heading"] = Value::from(title);
    data["icon"] = Value::from(icon);
    data["blocks"] = nodes;
    data["status"] = session.get::<Value>(STATUS_KEY).unwrap_or(Value::Null);
    Ok(view("navis::auth.card", data))
}

/// A line of the card, in the reader's language, with `args` put in.
fn line(state: &State, request: &Request, text: &str, args: &[(&str, String)]) -> Block {
    let lang = shell::language(&state.0, request);
    crate::block::Text::new(state.0.i18n.get(&lang, text, args)).into()
}

/// The link back to the sign-in page, under a card's form.
fn back_to_sign_in(state: &State) -> Block {
    crate::block::Button::link("Back to sign in", state.0.url("/login"))
        .look(Look::Plain)
        .icon(crate::Icon::ArrowLeft)
        .into()
}

/// Keeps `text` for the next page's card, in `color`.
fn flash_status(
    state: &State,
    request: &Request,
    color: Color,
    text: &str,
    args: &[(&str, String)],
) -> laravel::Result<()> {
    let lang = shell::language(&state.0, request);
    let text = state.0.i18n.get(&lang, text, args);
    request
        .session()?
        .flash(STATUS_KEY, serde_json::json!({ "color": color.as_str(), "text": text }));
    Ok(())
}

/// Counts an attempt at `key` against `limit`: the words that say how long to wait when there
/// were too many, in the reader's language.
async fn too_many(state: &State, request: &Request, key: &str, limit: Limit) -> laravel::Result<Option<String>> {
    let Err(too_many) = laravel::rate_limit::attempt(key, limit).await? else {
        return Ok(None);
    };
    Ok(Some(wait_words(state, request, too_many.retry_after().as_secs())))
}

/// "Too many attempts. Try again in 40 seconds.", in the reader's language.
fn wait_words(state: &State, request: &Request, seconds: u64) -> String {
    let lang = shell::language(&state.0, request);
    let seconds = i64::try_from(seconds.max(1)).unwrap_or(i64::MAX);
    state.0.i18n.choice(
        &lang,
        "Too many attempts. Try again in :count second.|Too many attempts. Try again in :count seconds.",
        seconds,
        &[],
    )
}

/// What the mail of the panel says to the reader of `request`.
fn wording(state: &State, request: &Request) -> Wording {
    Wording {
        lang: shell::language(&state.0, request),
        brand: state.0.brand.clone(),
        i18n: state.0.i18n.clone(),
    }
}

/// The answer to a page before the panel for someone signed in who may enter it: the panel's
/// home.
async fn signed_in<U: PanelUser>(auth: &Auth<U>, state: &State) -> laravel::Result<Option<Response>> {
    let inside = auth.user().await?.is_some_and(|user| user.can_access_panel());
    Ok(inside.then(|| Redirect::to(state.0.url("/")).into_response()))
}

/// `GET {panel}/forgot-password`: asks for the email address to send a reset link to.
pub(crate) async fn show_forgot_password<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    if let Some(home) = signed_in(&auth, &state).await? {
        return Ok(home);
    }
    let form = InputForm::<ForgotPassword>::new()
        .field(ForgotPassword::email)
        .submit_label("Send reset link")
        .posting_to(request.path(), Look::Solid);
    let blocks = vec![
        line(
            &state,
            &request,
            "Give the email address of your account, and we'll send you a link to choose a new password.",
            &[],
        ),
        form,
        back_to_sign_in(&state),
    ];
    Ok(card::<U>(&state, &request, "Forgot your password?", blocks)?.into_response())
}

/// Thrown by the mail's sender for a user who may not enter the panel, so the framework forgets
/// the token it kept for them.
#[derive(Debug)]
struct NotOfThePanel;

impl std::fmt::Display for NotOfThePanel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("not a user of the panel")
    }
}

impl std::error::Error for NotOfThePanel {}

/// `POST {panel}/forgot-password`: sends a reset link to the address when it has an account
/// that may enter the panel. The answer is the same either way, and takes as long.
pub(crate) async fn forgot_password<U: PanelUser>(
    passwords: Passwords<U>,
    state: Inject<State>,
    input: ValidRequest<ForgotPassword>,
) -> laravel::Result<Response> {
    let started = Instant::now();
    let (form, request) = input.into_parts();
    let key = format!("navis-forgot-password:{}", request.ip());
    if let Some(wait) = too_many(&state, &request, &key, FORGOT_PASSWORD).await? {
        invalid!(email => wait);
    }
    let wording = wording(&state, &request);
    let sent = passwords
        .send_reset_link_with(&form.email, async |user, token| {
            if !user.can_access_panel() {
                return Err(laravel::Error::new(404, NotOfThePanel));
            }
            let url = laravel::url::route(
                show_reset_password::<U>,
                [("token", token.as_str()), ("email", form.email.as_str())],
            )?;
            laravel::mail::to(Address::new(user.email()).with_name(user.name()))
                .queue(ResetLinkEmail { url, token, wording })
                .await
        })
        .await;
    match sent {
        Err(error) if !error.is::<NotOfThePanel>() => return Err(error),
        _ => {}
    }
    if let Some(rest) = RESET_REQUEST_TAKES.checked_sub(started.elapsed()) {
        laravel::task::sleep(rest).await;
    }
    flash_status(
        &state,
        &request,
        Color::Success,
        "If that address has an account, a link to choose a new password is on its way.",
        &[],
    )?;
    Ok(Redirect::to(state.0.url("/forgot-password")).into_response())
}

/// `GET {panel}/reset-password/{token}?email=..`: the form that chooses a new password, or,
/// for a link that no longer works, a page that says so and asks for another.
pub(crate) async fn show_reset_password<U: PanelUser>(
    auth: Auth<U>,
    passwords: Passwords<U>,
    state: Inject<State>,
    Params(token): Params<String>,
    request: Request,
) -> laravel::Result<Response> {
    if let Some(home) = signed_in(&auth, &state).await? {
        return Ok(home);
    }
    let email = form_urlencoded::parse(request.uri().query().unwrap_or("").as_bytes())
        .find(|(name, _)| name == "email")
        .map(|(_, email)| email.to_lowercase())
        .unwrap_or_default();
    let works = match passwords.validate(&email, &token).await? {
        Some(user) => user.can_access_panel(),
        None => false,
    };
    // A form sent back with what was wrong with it shows again, whatever the token says now.
    let sent_back = request.session()?.get::<Value>("errors").is_some();
    if !works && !sent_back {
        return Ok(dead_reset_link::<U>(&state, &request)?.into_response());
    }
    let form = InputForm::<ResetPassword>::new()
        .fill(serde_json::json!({ "email": email }))
        .field(ResetPassword::email)
        .field(ResetPassword::password)
        .label("New password")
        .field(ResetPassword::password_confirmation)
        .label("Confirm password")
        .submit_label("Reset password")
        .posting_to(request.path(), Look::Solid);
    let blocks = vec![form, back_to_sign_in(&state)];
    Ok(card::<U>(&state, &request, "Choose a new password", blocks)?.into_response())
}

/// The page of a reset link that has expired, was used, or was changed.
fn dead_reset_link<U: PanelUser>(state: &State, request: &Request) -> laravel::Result<laravel::view::View> {
    let blocks = vec![
        line(
            state,
            request,
            "This link has expired or was already used. Ask for a new one.",
            &[],
        ),
        crate::block::Button::link("Send a new link", state.0.url("/forgot-password")).into(),
        back_to_sign_in(state),
    ];
    card::<U>(state, request, "This link doesn't work", blocks)
}

/// `POST {panel}/reset-password/{token}`: stores the new password when the link still works
/// for a user who may enter the panel, and goes on to the sign-in page. Every device the user
/// was signed in on is signed out.
pub(crate) async fn reset_password<U: PanelUser>(
    passwords: Passwords<U>,
    state: Inject<State>,
    Params(token): Params<String>,
    input: ValidRequest<ResetPassword>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let key = format!("navis-reset-password:{}", request.ip());
    if let Some(wait) = too_many(&state, &request, &key, RESET_PASSWORD).await? {
        invalid!(email => wait);
    }
    let lang = shell::language(&state.0, &request);
    let dead = || -> laravel::Error {
        let text = state.0.i18n.get(
            &lang,
            "This link has expired or was already used. Ask for a new one.",
            &[],
        );
        laravel::validation::InvalidInput::new().with("email", text).into()
    };
    match passwords.validate(&form.email, &token).await? {
        Some(user) if user.can_access_panel() => {}
        _ => return Err(dead()),
    }
    if let Err(error) = passwords.reset(&form.email, &token, &form.password).await {
        // Another request took the token first.
        return Err(if error.is::<laravel::validation::InvalidInput>() {
            dead()
        } else {
            error
        });
    }
    flash_status(
        &state,
        &request,
        Color::Success,
        "Your password is changed. Sign in with the new one.",
        &[],
    )?;
    Ok(Redirect::to(state.0.url("/login")).into_response())
}

/// Sends the signed-in user to the page that asks them to verify their email address: the
/// gate of every page of the panel, while they haven't.
pub(super) fn to_verify_email(state: &State, request: &Request) -> Response {
    let notice = state.0.url("/verify-email");
    if request.header("hx-request") == Some("true") {
        return ().into_response().with_header("HX-Redirect", notice);
    }
    Redirect::to(notice).into_response()
}

/// The signed-in user who may enter the panel and the panel's verification, or the answer for
/// everyone else: a guest to the sign-in page, a verified user to the panel's home.
async fn unverified<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    request: &Request,
) -> laravel::Result<Result<(U, crate::auth::Verification), Response>> {
    let Some(verification) = state.0.verification else {
        return Err(laravel::abort(404));
    };
    let Some(user) = auth.user().await? else {
        return Ok(Err(to_sign_in(state, request)?));
    };
    if !user.can_access_panel() {
        return Err(laravel::abort(403));
    }
    if (verification.verified)(&user) {
        return Ok(Err(Redirect::to(state.0.url("/")).into_response()));
    }
    Ok(Ok((user, verification)))
}

/// Queues the mail with a link that verifies `user`'s address.
async fn send_verification<U: PanelUser>(
    state: &State,
    request: &Request,
    verification: crate::auth::Verification,
    user: &U,
) -> laravel::Result<()> {
    let Some(address) = (verification.address)(user) else {
        return Ok(());
    };
    let id = match serde_json::to_value(user.auth_id())? {
        Value::String(id) => id,
        id => id.to_string(),
    };
    let url = laravel::url::temporary_signed_route(
        verify_email::<U>,
        LINK_LIFETIME,
        [("id", id), ("hash", crate::auth::address_hash(&address))],
    )?;
    let wording = wording(state, request);
    laravel::mail::to(Address::new(address).with_name(user.name()))
        .queue(VerifyEmail { url, wording })
        .await
}

/// The blocks that ask for a new verification link and sign out, under the page's words.
fn resend_and_sign_out(state: &State) -> Vec<Block> {
    vec![
        InputForm::<NothingSent>::new()
            .submit_label("Send a new link")
            .posting_to(&state.0.url("/verify-email"), Look::Solid),
        InputForm::<NothingSent>::new()
            .submit_label("Sign out")
            .posting_to(&state.0.url("/logout"), Look::Outline),
    ]
}

/// `GET {panel}/verify-email`: tells a user who hasn't verified their address to open the link
/// in their mail, sending one on the first visit of the session.
pub(crate) async fn show_verify_email<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    let (user, verification) = match unverified(&auth, &state, &request).await? {
        Ok(found) => found,
        Err(response) => return Ok(response),
    };
    let session = request.session()?;
    if session.get::<bool>(VERIFICATION_SENT_KEY) != Some(true) {
        send_verification(&state, &request, verification, &user).await?;
        session.put(VERIFICATION_SENT_KEY, true);
    }
    let address = (verification.address)(&user).unwrap_or_default();
    let mut blocks = vec![
        line(
            &state,
            &request,
            "We sent a link to :email. Open it to finish signing in.",
            &[("email", address)],
        ),
        line(
            &state,
            &request,
            "No mail? Look in the spam folder, or ask for a new link.",
            &[],
        ),
    ];
    blocks.extend(resend_and_sign_out(&state));
    Ok(card::<U>(&state, &request, "Verify your email address", blocks)?.into_response())
}

/// `POST {panel}/verify-email`: sends a new verification link.
pub(crate) async fn resend_verification<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    let (user, verification) = match unverified(&auth, &state, &request).await? {
        Ok(found) => found,
        Err(response) => return Ok(response),
    };
    let id = serde_json::to_value(user.auth_id())?;
    let key = format!("navis-verification-resend:{id}");
    match too_many(&state, &request, &key, VERIFICATION_RESEND).await? {
        Some(wait) => flash_status(&state, &request, Color::Warning, &wait, &[])?,
        None => {
            send_verification(&state, &request, verification, &user).await?;
            flash_status(&state, &request, Color::Success, "A new link is on its way.", &[])?;
        }
    }
    Ok(Redirect::to(state.0.url("/verify-email")).into_response())
}

/// `GET {panel}/verify-email/{id}/{hash}`: the link of the mail. It verifies the signed-in
/// user's address when it is theirs, signed and not expired, and goes on to the panel; a guest
/// signs in first and comes back to it.
pub(crate) async fn verify_email<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let (_, verification) = match unverified(&auth, &state, &request).await? {
        Ok(found) => found,
        Err(response) => return Ok(response),
    };
    let key = format!("navis-verification-verify:{}", request.ip());
    if let Some(wait) = too_many(&state, &request, &key, VERIFICATION_VERIFY).await? {
        let blocks = vec![crate::block::Text::new(wait).into()];
        let page = card::<U>(&state, &request, "Verify your email address", blocks)?;
        return Ok((StatusCode::TOO_MANY_REQUESTS, page).into_response());
    }
    match (verification.verify)(parts).await {
        Ok(()) => {
            let lang = shell::language(&state.0, &request);
            let notice = Notice::new(
                Color::Success,
                state.0.i18n.get(&lang, "Your email address is verified.", &[]),
            );
            back_with(&state.0, &request, vec![notice], state.0.url("/")).await
        }
        Err(error) if error.status() == StatusCode::FORBIDDEN => {
            let mut blocks = vec![line(
                &state,
                &request,
                "It has expired, or it was sent for another address. Ask for a new one.",
                &[],
            )];
            blocks.extend(resend_and_sign_out(&state));
            let page = card::<U>(&state, &request, "This link doesn't work", blocks)?;
            Ok((StatusCode::FORBIDDEN, page).into_response())
        }
        Err(error) => Err(error),
    }
}

/// What the page that asks for a second factor's code sends.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct SecondFactorCode {
    #[validate(required)]
    code: Password,
}

#[allow(non_upper_case_globals, reason = "a field is named as the struct names it")]
impl SecondFactorCode {
    const code: InputField<Self, Password> = InputField::new("code");
}

/// Back to the sign-in page when no code is awaited: after ten minutes the framework forgets the
/// password was right, and leaves a word of it in the session.
fn sign_in_again(state: &State, request: &Request) -> laravel::Result<Response> {
    if let Some(expired) = request.session()?.get::<String>("status") {
        flash_status(state, request, Color::Warning, &expired, &[])?;
    }
    Ok(Redirect::to(state.0.url("/login")).into_response())
}

/// `GET {panel}/two-factor-challenge`: the framework's challenge page too, by its mark, once the
/// application adds the panel's marks with `auth.discover("navis")`. A marked handler can't be
/// generic, so the one for the panel's type of user is kept in its settings.
#[laravel::auth::page(two_factor_challenge)]
pub(crate) async fn show_two_factor_challenge(
    state: Inject<State>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let Some(second_factor) = state.0.second_factor else {
        return Err(laravel::abort(404));
    };
    (second_factor.ask)(state, raw).await
}

/// `POST {panel}/two-factor-challenge`: the code.
pub(crate) async fn two_factor_challenge(
    state: Inject<State>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let Some(second_factor) = state.0.second_factor else {
        return Err(laravel::abort(404));
    };
    (second_factor.sign_in)(state, raw).await
}

/// Asks a user whose password was right for the code of their second factor.
pub(crate) async fn ask_for_code<U: PanelUser + TwoFactorAuthenticatable>(
    state: Inject<State>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (mut parts, request) = split(raw).await?;
    let auth = Auth::<U>::from_request_parts(&mut parts, &()).await?;
    if let Some(home) = signed_in(&auth, &state).await? {
        return Ok(home);
    }
    let two_factor = TwoFactor::<U>::from_request_parts(&mut parts, &()).await?;
    if two_factor.challenged_user().await?.is_none() {
        return sign_in_again(&state, &request);
    }
    let form = InputForm::<SecondFactorCode>::new()
        .field(SecondFactorCode::code)
        .label("Authentication code")
        .autofocus()
        .submit_label("Sign in")
        .posting_to(request.path(), Look::Solid);
    let blocks = vec![
        line(
            &state,
            &request,
            "Enter the code your authenticator app shows. Without your phone, enter a recovery code.",
            &[],
        ),
        form,
        back_to_sign_in(&state),
    ];
    let page = card_with_icon::<U>(&state, &request, "Enter your code", Some("smartphone"), blocks)?;
    Ok(page.into_response().with_header("cache-control", "no-store"))
}

/// Signs the user in when the code is right, and goes on to the page they asked for.
pub(crate) async fn sign_in_with_code<U: PanelUser + TwoFactorAuthenticatable>(
    state: Inject<State>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (mut parts, request) = split(raw).await?;
    let form = request.validate::<SecondFactorCode>().await?;
    let two_factor = TwoFactor::<U>::from_request_parts(&mut parts, &()).await?;
    if two_factor.challenged_user().await?.is_none() {
        return sign_in_again(&state, &request);
    }
    let user = two_factor.challenge(&form.code).await?;
    // Someone who signed in to the application itself may not be a user of the panel.
    let home = if user.can_access_panel() {
        state.0.url("/")
    } else {
        "/".to_owned()
    };
    let next = request.session()?.pull::<String>(INTENDED_KEY).unwrap_or(home);
    Ok(Redirect::to(next).into_response())
}

/// `GET {panel}/profile`: the signed-in user's own page.
pub(crate) async fn profile<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    raw: laravel::axum::extract::Request,
) -> laravel::Result<Response> {
    let (parts, request) = split(raw).await?;
    let visit = match enter(&auth, &state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let Some(page) = state.0.profile else {
        return Err(laravel::abort(404));
    };
    let answer = page_of_blocks(
        &state,
        visit,
        "/profile",
        page,
        About::default(),
        serde_json::json!({}),
        (parts, &request),
    )
    .await?;
    // A key and recovery codes are on it: nobody finds them with the back button after signing out.
    Ok(if state.0.second_factor.is_some() {
        answer.with_header("cache-control", "no-store")
    } else {
        answer
    })
}

/// What a form of the profile page sent, read before its handler: which form, the new email
/// address of the details' form, and whether it asks for the current password.
#[laravel::input]
#[validate(anyone)]
struct ProfileSent {
    #[serde(default, rename = "_form")]
    form: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    current_password: Option<String>,
}

/// `POST {panel}/profile`: what a form of the profile page sent, given to its handler. Wrong
/// current passwords are counted: after five a minute, the forms that ask for it wait. When the
/// details' form saves a new email address, the old one is told.
pub(crate) async fn profile_submit<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    FormRequest(raw): FormRequest,
) -> laravel::Result<Response> {
    send_profile(&auth, &state, raw, None).await
}

/// [`profile_submit`], or with `next` a Precognition request, which saves nothing.
pub(super) async fn send_profile<U: PanelUser>(
    auth: &Auth<U>,
    state: &State,
    raw: laravel::axum::extract::Request,
    next: Option<Next>,
) -> laravel::Result<Response> {
    let (parts, mut request) = split(raw).await?;
    let visit = match enter(auth, state, &request).await? {
        Ok(visit) => visit,
        Err(response) => return Ok(response),
    };
    let Some(page) = state.0.profile else {
        return Err(laravel::abort(404));
    };
    let sent = request.validate::<ProfileSent>().await?;
    let id = serde_json::to_value(visit.user.auth_id())?;
    let key = format!("navis-current-password:{id}");
    if sent.current_password.is_some()
        && let Err(too_many) = laravel::rate_limit::check(&key, CURRENT_PASSWORD).await?
    {
        let wait = wait_words(state, &request, too_many.retry_after().as_secs());
        return Err(laravel::validation::InvalidInput::new()
            .with("current_password", wait)
            .into());
    }
    let user = visit.user.clone();
    let saves = next.is_none();
    let answer = page_submit(state, visit, page, (None, None), (parts, &mut request), next).await;
    match &answer {
        Err(error) if wrong_current_password(error) => laravel::rate_limit::hit(&key, CURRENT_PASSWORD).await?,
        Ok(_) if saves && sent.form.as_deref() == Some("details") => {
            let old = user.email();
            if let Some(new) = sent.email.filter(|new| !new.trim().eq_ignore_ascii_case(old.trim())) {
                let wording = wording(state, &request);
                laravel::mail::to(Address::new(old).with_name(user.name()))
                    .queue(EmailChanged {
                        new: new.trim().to_owned(),
                        wording,
                    })
                    .await?;
            }
        }
        _ => {}
    }
    answer
}

/// Whether `error` says the current password given was wrong.
fn wrong_current_password(error: &laravel::Error) -> bool {
    error
        .downcast_ref::<laravel::validation::InvalidInput>()
        .is_some_and(|invalid| invalid.errors().contains_key("current_password"))
}

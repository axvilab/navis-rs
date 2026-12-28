//! Signing in and out, and the visitor's language, theme and density.

use super::*;

/// Where the framework keeps the address `Redirect::intended` goes to.
pub(super) const INTENDED_KEY: &str = "url.intended";

/// `GET {panel}/login`: the sign-in form. Someone already signed in goes to the dashboard.
pub(crate) async fn show_login<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    request: Request,
) -> laravel::Result<Response> {
    if auth.user().await?.is_some_and(|user| user.can_access_panel()) {
        return Ok(Redirect::to(state.0.url("/")).into_response());
    }
    let lang = shell::language(&state.0, &request);
    let title = state.0.i18n.get(&lang, "Please sign in", &[]);
    let page = Page {
        title,
        current: "/login",
    };
    let visitor = Visitor::<U>::guest(&lang, shell::look(&state.0, &request));
    let mut data = shell::context(&state.0, &visitor, &page);
    // What a page before it says once it is done, such as "your password is changed".
    data["status"] = request.session()?.get::<Value>(STATUS_KEY).unwrap_or(Value::Null);
    data["note"] = login_note(&state.0, &lang);
    if state.0.password_reset {
        data["forgot_url"] = Value::from(state.0.url("/forgot-password"));
    }
    Ok(view("navis::auth.login", data).into_response())
}

/// What the panel says above the sign-in form, if anything.
pub(crate) fn login_note(settings: &crate::panel::Settings, lang: &str) -> Value {
    settings
        .login_note
        .as_ref()
        .map_or(Value::Null, |note| Value::from(settings.i18n.get(lang, note, &[])))
}

/// What the sign-in form sends.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct SignIn {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: Option<String>,
}

/// `POST {panel}/login`: signs in. Wrong credentials and users who may not enter the panel get the
/// same answer, so the form doesn't tell which accounts exist.
pub(crate) async fn login<U: PanelUser>(
    auth: Auth<U>,
    state: Inject<State>,
    input: ValidRequest<SignIn>,
) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let checked = auth.validate(&form.email, &form.password).await;
    let user = match checked.map_err(under_email::<U>)? {
        Some(user) if user.can_access_panel() => user,
        _ => {
            let lang = shell::language(&state.0, &request);
            let text = state
                .0
                .i18n
                .get(&lang, "These credentials do not match our records.", &[]);
            invalid!(email => text)
        }
    };
    let home = state.0.url("/");
    let session = request.session()?;
    let next: Option<String> = session.pull(NEXT_KEY);
    // Only back into the panel: never to an address a link could have planted.
    let target = next.filter(|next| inside_panel(next, &state.0.path)).unwrap_or(home);
    if user.two_factor().is_some() {
        // The page that asks for the code, the panel's or the application's, leads here after it.
        session.put(INTENDED_KEY, &target);
    }
    // For a user with a second factor this is an error that leads to that page: they stay a guest.
    auth.login(&user)
        .with_two_factor()
        .remember(form.remember.is_some())
        .await?;
    Ok(Redirect::to(target).into_response())
}

/// The framework says how long to wait after too many tries for one account under the name of the
/// user's login column, which the sign-in form calls `email`.
fn under_email<U: PanelUser>(error: laravel::Error) -> laravel::Error {
    let wait = error
        .downcast_ref::<laravel::validation::InvalidInput>()
        .and_then(|invalid| invalid.errors().get(U::LOGIN_FIELD)?.first().cloned());
    match wait {
        Some(wait) => laravel::Error::new(
            error.status(),
            laravel::validation::InvalidInput::new().with("email", wait),
        ),
        None => error,
    }
}

/// Back to the page a form of the panel's own was sent from, such as the user menu's or the
/// column manager's: the page the browser says it came from, when it is the panel's; else the
/// panel's home. Never to another site, whatever the browser sends.
pub(super) fn back_in_panel(state: &State, request: &Request) -> Redirect {
    let home = state.0.url("/");
    let back = request
        .header("referer")
        .map(local_part)
        .filter(|local| inside_panel(local, &state.0.path))
        .map_or(home, str::to_owned);
    Redirect::to(back)
}

/// `POST {panel}/logout`: signs out and shows the sign-in page.
pub(crate) async fn logout<U: PanelUser>(auth: Auth<U>, state: Inject<State>) -> laravel::Result<Redirect> {
    auth.logout().await?;
    Ok(Redirect::to(state.0.url("/login")))
}

/// What the language buttons in the user menu send.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct PickLanguage {
    #[validate(required, max_length(16))]
    lang: String,
}

/// `POST {panel}/language`: remembers the language for this session.
pub(crate) async fn language(state: Inject<State>, input: ValidRequest<PickLanguage>) -> laravel::Result<Redirect> {
    let (form, request) = input.into_parts();
    if let Some(code) = state.0.i18n.enabled(&form.lang) {
        request.session()?.put(LANGUAGE_KEY, code);
    }
    Ok(back_in_panel(&state, &request))
}

/// What the theme buttons in the user menu send.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct PickTheme {
    #[validate(required, max_length(16))]
    theme: String,
}

/// `POST {panel}/theme`: remembers the theme for this browser.
pub(crate) async fn theme(state: Inject<State>, input: ValidRequest<PickTheme>) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let picked = Theme::parse(&form.theme).filter(|_| state.0.theme_switch);
    Ok(remember_look(&state, &request, THEME_COOKIE, picked.map(Theme::as_str)))
}

/// What the density buttons in the user menu send.
#[laravel::input]
#[validate(anyone)]
pub(crate) struct PickDensity {
    #[validate(required, max_length(16))]
    density: String,
}

/// `POST {panel}/density`: remembers the density for this browser.
pub(crate) async fn density(state: Inject<State>, input: ValidRequest<PickDensity>) -> laravel::Result<Response> {
    let (form, request) = input.into_parts();
    let picked = Density::parse(&form.density).filter(|_| state.0.density_switch);
    Ok(remember_look(
        &state,
        &request,
        DENSITY_COOKIE,
        picked.map(Density::as_str),
    ))
}

/// Keeps a pick of the user menu in the cookie `name`, which the next page is drawn by. The
/// script, which already shows the pick, gets nothing back; a form sent without it goes back to
/// its page. A pick the panel doesn't offer changes nothing.
fn remember_look(state: &State, request: &Request, name: &str, picked: Option<&str>) -> Response {
    let response = if request.header("x-requested-with") == Some("XMLHttpRequest") {
        Response::new("").with_status(StatusCode::NO_CONTENT)
    } else {
        back_in_panel(state, request).into_response()
    };
    match picked {
        Some(value) => response.with_cookie(Cookie::new(name, value).path(state.0.cookie_path()).forever()),
        None => response,
    }
}

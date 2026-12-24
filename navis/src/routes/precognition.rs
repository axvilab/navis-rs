//! A form's fields checked before it is sent, on a step's "Next" and as they are filled in: the
//! framework's Precognition, with what only the panel knows of a form.
//!
//! The framework marks the request, has the form's input struct check the fields asked about and
//! answers with a 204 or with what is wrong as JSON. The panel finds the form the request is for
//! and who may send it, reads the fields' kinds, and says what is wrong in the reader's language.

use std::marker::PhantomData;

use laravel::axum::extract::{FromRequestParts, Request as RawRequest};
use laravel::axum::response::{IntoResponse as _, Response as RawResponse};
use laravel::http::{HeaderValue, Middleware, Next};

use super::*;
use crate::form::{FieldsCheck, FormCheck};

const ONLY: &str = "precognition-validate-only";

/// How deep the errors of one field are named: `lines.0.tags.1` is three under `lines`.
const DEEPEST: usize = 4;

/// The routes that take a form.
#[derive(Clone, Copy)]
pub(crate) enum FormRoute {
    Dashboard,
    Profile,
    Store,
    Update,
    RecordPage,
    RowAction,
    BulkAction,
}

/// Prepares a Precognition request as the route's handler prepares a form to save, and lets it on
/// to [`SentForm`]'s place in the handler, where its fields are checked. Any other request
/// goes by. On a route that is `precognitive()`.
pub(crate) struct Precognitive<U> {
    route: FormRoute,
    user: PhantomData<fn() -> U>,
}

impl<U> Precognitive<U> {
    pub(crate) const fn of(route: FormRoute) -> Self {
        Self {
            route,
            user: PhantomData,
        }
    }
}

impl<U: PanelUser> Middleware for Precognitive<U> {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if !request.is_precognitive() {
            return Ok(next.run(request).await);
        }
        let (mut parts, body) = request.into_http().into_parts();
        let (auth, state) = match (
            argument::<Auth<U>>(&mut parts).await,
            argument::<Inject<State>>(&mut parts).await,
        ) {
            (Ok(auth), Ok(state)) => (auth, state),
            (Err(response), _) | (_, Err(response)) => return Ok(response),
        };
        macro_rules! params {
            () => {
                match argument::<Address<_>>(&mut parts).await {
                    Ok(Address(params)) => params,
                    Err(response) => return Ok(response),
                }
            };
        }
        match self.route {
            FormRoute::Dashboard => {
                let raw = RawRequest::from_parts(parts, body);
                send_dashboard(&auth, &state, raw, Some(next)).await
            }
            FormRoute::Profile => {
                let raw = RawRequest::from_parts(parts, body);
                send_profile(&auth, &state, raw, Some(next)).await
            }
            FormRoute::Store => {
                let slug = params!();
                let raw = RawRequest::from_parts(parts, body);
                send_new(&auth, &state, slug, raw, Some(next)).await
            }
            FormRoute::Update => {
                let address = params!();
                let raw = RawRequest::from_parts(parts, body);
                send_record(&auth, &state, address, raw, Some(next)).await
            }
            FormRoute::RecordPage => {
                let address = params!();
                let raw = RawRequest::from_parts(parts, body);
                send_record_page(&auth, &state, address, raw, Some(next)).await
            }
            FormRoute::RowAction | FormRoute::BulkAction => {
                let (slug, action): (String, String) = params!();
                let kind = match self.route {
                    FormRoute::RowAction => Kind::Row,
                    _ => Kind::Bulk,
                };
                let (parts, mut request) = split(RawRequest::from_parts(parts, body)).await?;
                let sent = (parts, &mut request);
                run_action(&auth, &state, (&slug, &action), kind, sent, Some(next)).await
            }
        }
    }
}

/// One of the handler's arguments, extracted as the framework extracts it.
async fn argument<T: FromRequestParts<()>>(parts: &mut Parts) -> Result<T, Response> {
    T::from_request_parts(parts, &())
        .await
        .map_err(|refused| Response::from_http(refused.into_response()))
}

/// What a form sent, the last argument of the handlers that take one. The fields of a
/// Precognition request that [`Precognitive`] prepared are checked here, as the framework checks
/// those of a handler that takes a `ValidRequest<T>`; the handler doesn't run then.
pub(crate) struct FormRequest(pub(super) RawRequest);

/// The check of a prepared Precognition request's fields.
#[derive(Clone, Copy)]
struct Prepared(FieldsCheck);

impl<S: Send + Sync> FromRequest<S> for FormRequest {
    type Rejection = RawResponse;

    async fn from_request(mut raw: RawRequest, _state: &S) -> Result<Self, RawResponse> {
        match raw.extensions_mut().remove::<Prepared>() {
            Some(Prepared(check)) => Err((check.asked)(raw).await),
            None => Ok(Self(raw)),
        }
    }
}

/// Has the fields a prepared Precognition request asks about checked, and answers with what is
/// wrong with them: what their kinds couldn't read, `refused`, then what `check`'s input struct
/// says. Takes the request out of `request`.
pub(super) async fn check_ahead(
    next: Next,
    request: &mut Request,
    check: FormCheck,
    refused: Option<InvalidInput>,
    (state, lang): (&State, &str),
) -> laravel::Result<Response> {
    let mut request = std::mem::replace(request, Request::from_http(RawRequest::default()));
    let asked = check.asked(request.header(ONLY));
    request
        .headers_mut()
        .insert(ONLY, HeaderValue::from_str(&patterns(&asked))?);
    request.extensions_mut().insert(Prepared(check.check));
    let refused = refused.map(|errors| form::only_of(&errors, &asked));
    let response = next.run(request).await;
    let read = match response.error() {
        Some(error) => match error.downcast_ref::<InvalidInput>() {
            Some(errors) => Some(errors.clone()),
            // Not about the fields, such as a 403 of the input struct's `authorize`.
            None => return Ok(response),
        },
        None => None,
    };
    if read.is_none() && refused.as_ref().is_none_or(InvalidInput::is_empty) {
        return Ok(response);
    }
    let errors = form::with_kinds(refused, read);
    let errors = crate::i18n::relabel(errors, &check.labels, &state.0.i18n, lang);
    Err(ValidationError::Invalid(of_whole_morphs(errors, &check.morphs)).into())
}

/// The names of `fields` as the framework matches them, with what is inside each: its patterns
/// take one part of a name each, `lines.*.quantity`.
fn patterns(fields: &[String]) -> String {
    let within = |field: &String| {
        (0..=DEEPEST)
            .map(|deep| format!("{field}{}", ".*".repeat(deep)))
            .collect::<Vec<_>>()
    };
    fields.iter().flat_map(within).collect::<Vec<_>>().join(",")
}

#[cfg(test)]
mod tests {
    use super::patterns;

    #[test]
    fn a_field_is_asked_about_with_what_is_inside_it() {
        assert_eq!(patterns(&[]), "");
        assert_eq!(
            patterns(&["lines".to_owned()]),
            "lines,lines.*,lines.*.*,lines.*.*.*,lines.*.*.*.*"
        );
    }
}

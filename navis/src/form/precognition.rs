//! What a form's fields are checked by before it is sent, on a step's "Next" and as they are
//! filled in: the framework's Precognition on the form's input struct.

use std::borrow::Cow;
use std::pin::Pin;
use std::sync::Arc;

use laravel::axum::extract::{FromRequest, Request as RawRequest};
use laravel::axum::response::Response as RawResponse;
use laravel::http::{IntoResponse, NoContent, Request};
use laravel::validation::{InvalidInput, ValidRequest, ValidationError};

use super::*;

/// Checks the fields a Precognition request names by the rules of a form's input struct, as the
/// framework does, and answers as it does.
#[doc(hidden)]
pub type FieldsCheck = fn(RawRequest) -> Pin<Box<dyn Future<Output = RawResponse> + Send>>;

/// [`FieldsCheck`] by the input struct `T`.
#[doc(hidden)]
pub fn check_fields<T>(request: RawRequest) -> Pin<Box<dyn Future<Output = RawResponse> + Send>>
where
    T: serde::de::DeserializeOwned + laravel::validation::ValidatesRequest + Send + 'static,
{
    Box::pin(async move {
        if request.extensions().get::<WholeForm>().is_some() {
            let answer = match Request::from_request(request, &()).await {
                Ok(request) => validated::<T>(&request).await.err(),
                Err(answer) => return answer.into_response().into_http(),
            };
            let mut response = NoContent.into_response().into_http();
            if let Some(refused) = answer {
                response.extensions_mut().insert(Refused(Arc::new(refused)));
            }
            return response;
        }
        match ValidRequest::<T>::from_request(request, &()).await {
            Ok(_) => NoContent.into_response().into_http(),
            Err(answer) => answer,
        }
    })
}

/// The unique columns of the record a request changes that keep the value they have. The framework
/// knows the record a `unique(.., ignore = route("key"))` leaves alone by the address, and a request
/// about many records has none of theirs: such a value is "taken" by the record itself.
#[derive(Clone)]
pub(crate) struct Unchanged(pub Vec<&'static str>);

/// The request's input read as `T` and checked by its rules, but for what they say of the
/// [`Unchanged`] values.
#[doc(hidden)]
pub async fn validated<T>(request: &Request) -> Result<T, ValidationError>
where
    T: serde::de::DeserializeOwned + laravel::validation::ValidatesRequest + Send,
{
    let errors = match request.validate::<T>().await {
        Err(ValidationError::Invalid(errors)) => errors,
        checked => return checked,
    };
    let Some(Unchanged(columns)) = request.extension::<Unchanged>() else {
        return Err(ValidationError::Invalid(errors));
    };
    let mut others = InvalidInput::new();
    for (field, messages) in errors.errors() {
        if !columns.contains(&field.as_str()) {
            for message in messages {
                others.add(field.clone(), message.clone());
            }
        }
    }
    if others.is_empty() {
        return request.parse::<T>().map_err(ValidationError::Failed);
    }
    Err(ValidationError::Invalid(others))
}

/// Marks a request made by the panel itself, whose every field is checked, and whose errors it reads
/// from the answer as [`Refused`].
#[derive(Clone, Copy)]
struct WholeForm;

#[derive(Clone)]
struct Refused(Arc<ValidationError>);

/// What a form's fields are checked by before it is sent.
pub(crate) struct FormCheck {
    pub check: FieldsCheck,
    /// The fields that may be asked about.
    fields: Vec<&'static str>,
    /// Each morph-to's two fields: what its record is, and the record.
    pub morphs: Vec<(&'static str, &'static str)>,
    /// What the messages call the fields.
    pub labels: Vec<(Cow<'static, str>, Label)>,
}

impl FormCheck {
    /// Of the form of `fields`, without those `withheld` from the user, and without its files,
    /// which come only with the whole form.
    pub(crate) fn of(fields: &[FieldSpec], withheld: &[&str], check: FieldsCheck, names: &Names<'_>) -> Self {
        let may_ask = |spec: &&FieldSpec| !is_file(&spec.field.kind) && !withheld.contains(&spec.field.name);
        Self {
            check,
            fields: fields.iter().filter(may_ask).map(|spec| spec.field.name).collect(),
            morphs: Vec::new(),
            labels: labels_of(fields, names),
        }
    }

    /// What the input struct says of every field of `request`; nothing is written.
    pub(crate) async fn whole(&self, mut request: Request) -> laravel::Result<Option<InvalidInput>> {
        request.extensions_mut().insert(WholeForm);
        let mut answer = (self.check)(request.into_http()).await;
        let refused = answer.extensions_mut().remove::<Refused>();
        match refused.and_then(|Refused(refused)| Arc::into_inner(refused)) {
            Some(ValidationError::Invalid(errors)) => Ok(Some(errors)),
            Some(ValidationError::Failed(error)) => Err(error),
            None if answer.status().is_success() => Ok(None),
            None => Err(laravel::abort(answer.status().as_u16())),
        }
    }

    /// What `only`, the request's own list, asks about: fields, and what is inside them, such as
    /// `lines.0.quantity`; every field without a list. A morph-to is asked about by the field that
    /// draws both of its own.
    pub(crate) fn asked(&self, only: Option<&str>) -> Vec<String> {
        let Some(only) = only else {
            return self.fields.iter().map(|&name| name.to_owned()).collect();
        };
        let known = |asked: &&str| self.fields.contains(&asked.split('.').next().unwrap_or(asked));
        let mut asked: Vec<String> = only
            .split(',')
            .map(str::trim)
            .filter(known)
            .map(str::to_owned)
            .collect();
        for (kind, key) in &self.morphs {
            if asked.iter().any(|name| name == key) && !asked.iter().any(|name| name == kind) {
                asked.push((*kind).to_owned());
            }
        }
        asked
    }
}

//! What a form's fields are checked by before it is sent, on a step's "Next" and as they are
//! filled in: the framework's Precognition on the form's input struct.

use std::borrow::Cow;
use std::pin::Pin;

use laravel::axum::extract::{FromRequest, Request as RawRequest};
use laravel::axum::response::Response as RawResponse;
use laravel::http::{IntoResponse, NoContent};
use laravel::validation::ValidRequest;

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
        match ValidRequest::<T>::from_request(request, &()).await {
            Ok(_) => NoContent.into_response().into_http(),
            Err(answer) => answer,
        }
    })
}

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

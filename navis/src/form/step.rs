//! What a step's "Next" is checked by: the framework's Precognition on the form's input struct.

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

/// What a step's "Next" is checked by.
pub(crate) struct StepCheck {
    pub check: FieldsCheck,
    /// The fields a step may ask about.
    fields: Vec<&'static str>,
    /// Each morph-to's two fields: what its record is, and the record.
    pub morphs: Vec<(&'static str, &'static str)>,
    /// What the messages call the fields.
    pub labels: Vec<(Cow<'static, str>, Label)>,
}

impl StepCheck {
    /// Of the form of `fields`, without those `withheld` from the user, in no step of theirs, and
    /// without its files, which "Next" doesn't send.
    pub(crate) fn of(fields: &[FieldSpec], withheld: &[&str], check: FieldsCheck, names: &Names<'_>) -> Self {
        let may_ask = |spec: &&FieldSpec| !is_file(&spec.field.kind) && !withheld.contains(&spec.field.name);
        Self {
            check,
            fields: fields.iter().filter(may_ask).map(|spec| spec.field.name).collect(),
            morphs: Vec::new(),
            labels: labels_of(fields, names),
        }
    }

    /// The fields that `only`, the request's own list, asks about; every one without a list. A
    /// step names a morph-to by the field that draws both of its own.
    pub(crate) fn asked(&self, only: Option<&str>) -> Vec<&'static str> {
        let Some(only) = only else {
            return self.fields.clone();
        };
        let named = |name: &str| only.split(',').any(|asked| asked.trim() == name);
        let mut asked: Vec<_> = self.fields.iter().copied().filter(|name| named(name)).collect();
        for (kind, key) in &self.morphs {
            if asked.contains(key) && !asked.contains(kind) {
                asked.push(kind);
            }
        }
        asked
    }
}

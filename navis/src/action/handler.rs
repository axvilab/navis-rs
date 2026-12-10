//! An action's closure is a handler, as a route's: its arguments are extractors, such as
//! `RecordContext<User, Product>` or `Inject<Stock>`, in any order, then what the panel prepared
//! for it, by position: the selected records of a bulk action, the record and the form of a
//! field's action, and last the input struct of an action that asks something.

use std::any::{Any, TypeId};
use std::future::Future;
use std::sync::Arc;

use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;
use laravel::http::Request;
use laravel::validation::{ValidatesRequest, ValidationError};
use serde::de::DeserializeOwned;

use super::{Boxed, Done, Read, Values, WithInput};
use crate::form::probe::Field;
use crate::page::{ErasedPage, extract};

/// The input struct an action's closure takes last: its type, the fields its form is generated
/// from, and how it is read from the request.
#[doc(hidden)]
pub struct Asked {
    pub(crate) id: TypeId,
    pub(crate) name: &'static str,
    pub(crate) fields: Vec<Field>,
    pub(crate) read: Read,
}

impl Asked {
    /// The input struct `T`.
    pub(crate) fn of<T>() -> Self
    where
        T: DeserializeOwned + ValidatesRequest + Send + 'static,
    {
        Self {
            id: TypeId::of::<T>(),
            name: std::any::type_name::<T>(),
            fields: crate::form::probe::fields::<T>(),
            read: Arc::new(|request: &Request| {
                Box::pin(async move {
                    match request.validate::<T>().await {
                        Ok(input) => Ok(Ok(Box::new(input) as Box<dyn Any + Send>)),
                        Err(ValidationError::Invalid(errors)) => Ok(Err(errors)),
                        Err(ValidationError::Failed(error)) => Err(error),
                    }
                })
            }),
        }
    }
}

/// The arguments of a closure that are all extractors.
#[doc(hidden)]
pub struct ByExtractors;

/// The arguments of a closure whose last is the input struct.
#[doc(hidden)]
pub struct ByInput;

/// The record as a closure's first argument, as row actions took it before they were handlers.
#[doc(hidden)]
pub struct ByRecord;

/// The input struct an action read, as its closure takes it.
fn input_of<T: 'static>(input: Box<dyn Any + Send>) -> laravel::Result<T> {
    input
        .downcast::<T>()
        .map(|input| *input)
        .map_err(|_| laravel::Error::msg("Navis: an action got another input than its closure takes"))
}

/// A row action's `run`: an async closure returning `navis::Result<Done>` whose arguments are
/// extractors, such as `RecordContext<User, Product>` for the record or `Inject<Stock>`, and
/// last, when the action asks something, its input struct.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't run as an action on one `{M}`",
    label = "not an action's `run`",
    note = "an action's `run` is an async closure returning `navis::Result<Done>`, whose arguments are \
            extractors, such as `RecordContext<User, {M}>` for the record or `Inject<Mailer>`, in any order, \
            and last, when the action asks something, its `#[laravel::input]` struct"
)]
pub trait RunHandler<M, Args>: Send + Sync + Sized + 'static {
    /// What the action asks: `()`, or `WithInput<T>` for the input struct `T`.
    type Asks;

    /// The input struct the closure takes last, if any.
    fn asks() -> Option<Asked>;

    /// Extracts the arguments and runs the closure on `record`, with the input read before.
    fn call(
        self: Arc<Self>,
        parts: Parts,
        record: M,
        input: Box<dyn Any + Send>,
    ) -> Boxed<'static, laravel::Result<Done>>;
}

/// A bulk action's `run_many`: an async closure returning `navis::Result<Done>` whose arguments
/// are extractors, then the selected records, `Vec<M>`, and last, when the action asks
/// something, its input struct.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't run as an action on several `{M}`",
    label = "not an action's `run_many`",
    note = "an action's `run_many` is an async closure returning `navis::Result<Done>`, whose arguments are \
            extractors, such as `PageContext<User>` or `Inject<Mailer>`, in any order, then the records, \
            `Vec<{M}>`, and last, when the action asks something, its `#[laravel::input]` struct"
)]
pub trait ManyHandler<M, Args>: Send + Sync + Sized + 'static {
    /// What the action asks: `()`, or `WithInput<T>` for the input struct `T`.
    type Asks;

    /// The input struct the closure takes last, if any.
    fn asks() -> Option<Asked>;

    /// Extracts the arguments and runs the closure on `records`, with the input read before.
    fn call(
        self: Arc<Self>,
        parts: Parts,
        records: Vec<M>,
        input: Box<dyn Any + Send>,
    ) -> Boxed<'static, laravel::Result<Done>>;
}

/// A field's action's `run_form`: an async closure returning `navis::Result<Done>` whose
/// arguments are extractors, then the record being edited, `Option<M>`, and what the form holds,
/// `Values<M>`.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't run as an action of a form's field of `{M}`",
    label = "not an action's `run_form`",
    note = "an action's `run_form` is an async closure returning `navis::Result<Done>`, whose arguments are \
            extractors, such as `PageContext<User>` or `Inject<Mailer>`, in any order, then the record being \
            edited, `Option<{M}>`, and what the form holds, `Values<{M}>`"
)]
pub trait FormHandler<M, Args>: Send + Sync + Sized + 'static {
    /// Extracts the arguments and runs the closure on the record and the form's values.
    fn call(
        self: Arc<Self>,
        parts: Parts,
        record: Option<M>,
        values: Values<M>,
    ) -> Boxed<'static, laravel::Result<Done>>;
}

/// The handlers of so many extractors, as the framework's own `Handler` is written for each
/// number of arguments: with or without the input struct last.
macro_rules! handlers {
    ($($kind:ident $name:ident),*) => {
        impl<F, Fut, M, $($kind,)*> RunHandler<M, (ByExtractors, $($kind,)*)> for F
        where
            F: Fn($($kind),*) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
            M: Send + Sync + 'static,
            $($kind: FromRequestParts<()> + Send + 'static, <$kind as FromRequestParts<()>>::Rejection: Into<laravel::Error>,)*
        {
            type Asks = ();

            fn asks() -> Option<Asked> {
                None
            }

            #[allow(unused_mut, reason = "a closure of no arguments extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts, record: M, _: Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> {
                Box::pin(async move {
                    ErasedPage::put_record(&mut parts, record)?;
                    $(let $name = extract::<$kind>(&mut parts).await?;)*
                    (*self)($($name),*).await
                })
            }
        }

        impl<F, Fut, M, T, $($kind,)*> RunHandler<M, (ByInput, $($kind,)* T)> for F
        where
            F: Fn($($kind,)* T) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
            M: Send + Sync + 'static,
            T: DeserializeOwned + ValidatesRequest + Send + 'static,
            $($kind: FromRequestParts<()> + Send + 'static, <$kind as FromRequestParts<()>>::Rejection: Into<laravel::Error>,)*
        {
            type Asks = WithInput<T>;

            fn asks() -> Option<Asked> {
                Some(Asked::of::<T>())
            }

            #[allow(unused_mut, reason = "a closure of the input alone extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts, record: M, input: Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> {
                Box::pin(async move {
                    ErasedPage::put_record(&mut parts, record)?;
                    $(let $name = extract::<$kind>(&mut parts).await?;)*
                    let input = input_of::<T>(input)?;
                    (*self)($($name,)* input).await
                })
            }
        }

        impl<F, Fut, M, $($kind,)*> ManyHandler<M, (ByExtractors, $($kind,)*)> for F
        where
            F: Fn($($kind,)* Vec<M>) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
            M: Send + 'static,
            $($kind: FromRequestParts<()> + Send + 'static, <$kind as FromRequestParts<()>>::Rejection: Into<laravel::Error>,)*
        {
            type Asks = ();

            fn asks() -> Option<Asked> {
                None
            }

            #[allow(unused_mut, unused_variables, reason = "a closure of the records alone extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts, records: Vec<M>, _: Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> {
                Box::pin(async move {
                    $(let $name = extract::<$kind>(&mut parts).await?;)*
                    (*self)($($name,)* records).await
                })
            }
        }

        impl<F, Fut, M, T, $($kind,)*> ManyHandler<M, (ByInput, $($kind,)* T)> for F
        where
            F: Fn($($kind,)* Vec<M>, T) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
            M: Send + 'static,
            T: DeserializeOwned + ValidatesRequest + Send + 'static,
            $($kind: FromRequestParts<()> + Send + 'static, <$kind as FromRequestParts<()>>::Rejection: Into<laravel::Error>,)*
        {
            type Asks = WithInput<T>;

            fn asks() -> Option<Asked> {
                Some(Asked::of::<T>())
            }

            #[allow(unused_mut, unused_variables, reason = "a closure of the records and the input extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts, records: Vec<M>, input: Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> {
                Box::pin(async move {
                    $(let $name = extract::<$kind>(&mut parts).await?;)*
                    let input = input_of::<T>(input)?;
                    (*self)($($name,)* records, input).await
                })
            }
        }

        impl<F, Fut, M, $($kind,)*> FormHandler<M, (ByExtractors, $($kind,)*)> for F
        where
            F: Fn($($kind,)* Option<M>, Values<M>) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
            M: Send + 'static,
            $($kind: FromRequestParts<()> + Send + 'static, <$kind as FromRequestParts<()>>::Rejection: Into<laravel::Error>,)*
        {
            #[allow(unused_mut, unused_variables, reason = "a closure of the record and the form alone extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts, record: Option<M>, values: Values<M>) -> Boxed<'static, laravel::Result<Done>> {
                Box::pin(async move {
                    $(let $name = extract::<$kind>(&mut parts).await?;)*
                    (*self)($($name,)* record, values).await
                })
            }
        }
    };
}

handlers!();
handlers!(A1 a1);
handlers!(A1 a1, A2 a2);
handlers!(A1 a1, A2 a2, A3 a3);
handlers!(A1 a1, A2 a2, A3 a3, A4 a4);
handlers!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5);
handlers!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6);
handlers!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7);
handlers!(A1 a1, A2 a2, A3 a3, A4 a4, A5 a5, A6 a6, A7 a7, A8 a8);

/// A row action's closure of the record alone, as row actions were written before they were
/// handlers: `async |product: Product| ..`. Take the record through `RecordContext` instead.
impl<F, Fut, M> RunHandler<M, (ByRecord,)> for F
where
    F: Fn(M) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
    M: Send + 'static,
{
    type Asks = ();

    fn asks() -> Option<Asked> {
        None
    }

    fn call(self: Arc<Self>, _: Parts, record: M, _: Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> {
        Box::pin(async move { (*self)(record).await })
    }
}

/// A row action's closure of the record and the input struct, as row actions were written
/// before they were handlers: `async |product: Product, input: Restock| ..`.
impl<F, Fut, M, T> RunHandler<M, (ByRecord, T)> for F
where
    F: Fn(M, T) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
    M: Send + 'static,
    T: DeserializeOwned + ValidatesRequest + Send + 'static,
{
    type Asks = WithInput<T>;

    fn asks() -> Option<Asked> {
        Some(Asked::of::<T>())
    }

    fn call(self: Arc<Self>, _: Parts, record: M, input: Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> {
        Box::pin(async move {
            let input = input_of::<T>(input)?;
            (*self)(record, input).await
        })
    }
}

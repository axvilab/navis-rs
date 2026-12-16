//! An action's closure is a handler, as a route's: its arguments are extractors, such as
//! `RecordContext<User, Product>` or `Inject<Stock>`, in any order, then what the panel prepared
//! for it, by position: the selected records of a bulk action, the record and the form of a
//! field's action, and last the input struct of an action that asks something.

use std::any::{Any, TypeId};
use std::future::Future;
use std::sync::Arc;

use laravel::axum::http::request::Parts;
use laravel::http::Request;
use laravel::validation::{ValidatesRequest, ValidationError};
use serde::de::DeserializeOwned;

use super::{Boxed, Done, Filled, Read, Values, WithInput};
use crate::form::probe::Field;
use crate::form::{FieldsCheck, check_fields};
use crate::page::ErasedPage;
use crate::parent::Need;
use crate::state::{Extract, InBulkAction, InFieldAction, InRowAction, extract};
use crate::user::UserType;

/// The input struct an action's closure takes last: its type, the fields its form is generated
/// from, and how it is read from the request.
#[doc(hidden)]
pub struct Asked {
    pub(crate) name: &'static str,
    pub(crate) fields: Vec<Field>,
    pub(crate) read: Read,
    pub(crate) check: FieldsCheck,
}

impl Asked {
    /// The input struct `T`.
    pub(crate) fn of<T>() -> Self
    where
        T: DeserializeOwned + ValidatesRequest + Send + 'static,
    {
        Self {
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
            check: check_fields::<T>,
        }
    }
}

/// The arguments of a closure that are all extractors.
#[doc(hidden)]
pub struct ByExtractors;

/// The arguments of a closure whose last is the input struct.
#[doc(hidden)]
pub struct ByInput;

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
            and last, when the action asks something, its `#[laravel::input]` struct; a `RecordContext` \
            names the action's own model, `{M}`"
)]
pub trait RunHandler<M, Args>: Send + Sync + Sized + 'static {
    /// What the action asks: `()`, or `WithInput<T>` for the input struct `T`.
    type Asks;

    /// The input struct the closure takes last, if any.
    fn asks() -> Option<Asked>;

    /// Whether one of the closure's extractors is the model itself.
    fn takes_the_model() -> bool;

    /// The types of user its contexts are written for.
    fn users() -> Vec<UserType>;

    /// What its extractors take besides the context: the parent, which the panel reads only for
    /// a closure that asks.
    fn needs() -> Vec<Need>;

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
            `Vec<{M}>`, and last, when the action asks something, its `#[laravel::input]` struct; \
            `RecordContext` holds one record, so it doesn't fit here"
)]
pub trait ManyHandler<M, Args>: Send + Sync + Sized + 'static {
    /// What the action asks: `()`, or `WithInput<T>` for the input struct `T`.
    type Asks;

    /// The input struct the closure takes last, if any.
    fn asks() -> Option<Asked>;

    /// The types of user its contexts are written for.
    fn users() -> Vec<UserType>;

    /// What its extractors take besides the context: the parent, which the panel reads only for
    /// a closure that asks.
    fn needs() -> Vec<Need>;

    /// Extracts the arguments and runs the closure on `records`, with the input read before.
    fn call(
        self: Arc<Self>,
        parts: Parts,
        records: Vec<M>,
        input: Box<dyn Any + Send>,
    ) -> Boxed<'static, laravel::Result<Done>>;
}

/// A field's action's `run_form`: an async closure returning `navis::Result<Filled>` whose
/// arguments are extractors, then the record being edited, `Option<M>`, and what the form holds,
/// `Values<M>`.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't run as an action of a form's field of `{M}`",
    label = "not an action's `run_form`",
    note = "an action's `run_form` is an async closure returning `navis::Result<Filled>`, whose arguments are \
            extractors, such as `PageContext<User>` or `Inject<Mailer>`, in any order, then the record being \
            edited, `Option<{M}>`, and what the form holds, `Values<{M}>`; `RecordContext` doesn't fit here, \
            the record comes by position"
)]
pub trait FormHandler<M, Args>: Send + Sync + Sized + 'static {
    /// The types of user its contexts are written for.
    fn users() -> Vec<UserType>;

    /// What its extractors take besides the context: the parent, which the panel reads only for
    /// a closure that asks.
    fn needs() -> Vec<Need>;

    /// Extracts the arguments and runs the closure on the record and the form's values.
    fn call(
        self: Arc<Self>,
        parts: Parts,
        record: Option<M>,
        values: Values<M>,
    ) -> Boxed<'static, laravel::Result<Done>>;
}

/// The types of user the extractors `$kind` running in `$state` are written for.
macro_rules! users {
    ($state:ty; $($kind:ident),*) => {
        {
            let users: &[Option<UserType>] = &[$(<$kind as Extract<$state>>::user()),*];
            users.iter().flatten().copied().collect()
        }
    };
}

/// What the extractors `$kind` running in `$state` take besides the context.
macro_rules! needs {
    ($state:ty; $($kind:ident),*) => {
        {
            let needs: &[Option<Need>] = &[$(<$kind as Extract<$state>>::need()),*];
            needs.iter().flatten().copied().collect()
        }
    };
}

/// The handlers of so many extractors, as the framework's own `Handler` is written for each
/// number of arguments: with or without the input struct last. Each extracts its arguments in
/// the state of its kind of action, so a context that doesn't fit there doesn't compile.
macro_rules! handlers {
    ($($kind:ident $name:ident),*) => {
        impl<F, Fut, M, $($kind,)*> RunHandler<M, (ByExtractors, $($kind,)*)> for F
        where
            F: Fn($($kind),*) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<Done>> + Send + 'static,
            M: Send + Sync + 'static,
            $($kind: Extract<InRowAction<M>> + 'static,)*
        {
            type Asks = ();

            fn asks() -> Option<Asked> {
                None
            }

            fn takes_the_model() -> bool {
                [$(TypeId::of::<$kind>()),*].contains(&TypeId::of::<M>())
            }

            fn users() -> Vec<UserType> {
                users!(InRowAction<M>; $($kind),*)
            }

            fn needs() -> Vec<Need> {
                needs!(InRowAction<M>; $($kind),*)
            }

            #[allow(unused_mut, reason = "a closure of no arguments extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts, record: M, _: Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> {
                Box::pin(async move {
                    ErasedPage::put_record(&mut parts, record)?;
                    $(let $name = extract::<$kind, InRowAction<M>>(&mut parts).await?;)*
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
            $($kind: Extract<InRowAction<M>> + 'static,)*
        {
            type Asks = WithInput<T>;

            fn asks() -> Option<Asked> {
                Some(Asked::of::<T>())
            }

            fn takes_the_model() -> bool {
                [$(TypeId::of::<$kind>()),*].contains(&TypeId::of::<M>())
            }

            fn users() -> Vec<UserType> {
                users!(InRowAction<M>; $($kind),*)
            }

            fn needs() -> Vec<Need> {
                needs!(InRowAction<M>; $($kind),*)
            }

            #[allow(unused_mut, reason = "a closure of the input alone extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts, record: M, input: Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> {
                Box::pin(async move {
                    ErasedPage::put_record(&mut parts, record)?;
                    $(let $name = extract::<$kind, InRowAction<M>>(&mut parts).await?;)*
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
            $($kind: Extract<InBulkAction<M>> + 'static,)*
        {
            type Asks = ();

            fn asks() -> Option<Asked> {
                None
            }

            fn users() -> Vec<UserType> {
                users!(InBulkAction<M>; $($kind),*)
            }

            fn needs() -> Vec<Need> {
                needs!(InBulkAction<M>; $($kind),*)
            }

            #[allow(unused_mut, unused_variables, reason = "a closure of the records alone extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts, records: Vec<M>, _: Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> {
                Box::pin(async move {
                    $(let $name = extract::<$kind, InBulkAction<M>>(&mut parts).await?;)*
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
            $($kind: Extract<InBulkAction<M>> + 'static,)*
        {
            type Asks = WithInput<T>;

            fn asks() -> Option<Asked> {
                Some(Asked::of::<T>())
            }

            fn users() -> Vec<UserType> {
                users!(InBulkAction<M>; $($kind),*)
            }

            fn needs() -> Vec<Need> {
                needs!(InBulkAction<M>; $($kind),*)
            }

            #[allow(unused_mut, unused_variables, reason = "a closure of the records and the input extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts, records: Vec<M>, input: Box<dyn Any + Send>) -> Boxed<'static, laravel::Result<Done>> {
                Box::pin(async move {
                    $(let $name = extract::<$kind, InBulkAction<M>>(&mut parts).await?;)*
                    let input = input_of::<T>(input)?;
                    (*self)($($name,)* records, input).await
                })
            }
        }

        impl<F, Fut, R, M, $($kind,)*> FormHandler<M, (ByExtractors, $($kind,)*)> for F
        where
            F: Fn($($kind,)* Option<M>, Values<M>) -> Fut + Send + Sync + 'static,
            Fut: Future<Output = laravel::Result<R>> + Send + 'static,
            R: Into<Filled>,
            M: Send + 'static,
            $($kind: Extract<InFieldAction<M>> + 'static,)*
        {
            fn users() -> Vec<UserType> {
                users!(InFieldAction<M>; $($kind),*)
            }

            fn needs() -> Vec<Need> {
                needs!(InFieldAction<M>; $($kind),*)
            }

            #[allow(unused_mut, unused_variables, reason = "a closure of the record and the form alone extracts nothing")]
            fn call(self: Arc<Self>, mut parts: Parts, record: Option<M>, values: Values<M>) -> Boxed<'static, laravel::Result<Done>> {
                Box::pin(async move {
                    $(let $name = extract::<$kind, InFieldAction<M>>(&mut parts).await?;)*
                    let filled: Filled = (*self)($($name,)* record, values).await?.into();
                    Ok(filled.into_done())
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

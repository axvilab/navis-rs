//! Where a handler runs, as a type: the state its arguments are extracted with. A page, a page's
//! form, a live block, a resource's `create`/`store`/`edit`/`update`/`destroy`, an action's closure and the
//! blocks a resource's screen works out on a visit each extract theirs in a state of their own, so an extractor that makes sense only in some places
//! is a compile error elsewhere: [`RecordContext`] holds one record, and only a handler about one
//! record of its model takes it. [`PageContext`] fits every handler. The framework's
//! extractors, such as `Inject<Mailer>` or `Authenticated<User>`, take any state, and so does an
//! extractor of a plugin written as `impl<S: Send + Sync> FromRequestParts<S>`; one written for
//! some states only, `impl<M> FromRequestParts<InRowAction<M>>`, fits only there.
//!
//! Besides its context, a handler that may be opened from a related list takes the list's record,
//! [`Parent`](crate::Parent), and the form for a new record and its save take the record a copy
//! starts from, [`Original`](crate::Original): each only in the states where it can be.
//!
//! A state names the model only, never the panel or its type of user: one resource may serve
//! several panels. It is a zero-sized marker: extracting in it costs what extracting in `()` did.

use std::future::Future;
use std::marker::PhantomData;

use laravel::axum::extract::FromRequestParts;
use laravel::axum::http::request::Parts;

use crate::page::{Doing, ErasedPage, PageContext, RecordContext};
use crate::user::{PanelUser, UserType};

/// A page of the panel's own, `#[navis::page]` without a record.
pub struct InPage(());

/// A page about one record of `M`: `#[navis::page(resource = ..)]` taking a `RecordContext`.
pub struct InRecordPage<M>(PhantomData<fn() -> M>);

/// A page form's handler, [`InputForm::run`](crate::InputForm::run). The form is built inside a
/// page, and its type doesn't say which, so a `RecordContext` fits here and gets the record of a
/// record's page: on another page it is an error when the form is sent.
pub struct InPageForm(());

/// A live block's handler, [`Live::new`](crate::block::Live::new). Like a page's form, the block
/// is built inside a page its type doesn't name, so a `RecordContext` fits here and gets the
/// record of a record's page: elsewhere the block shows that it couldn't load.
pub struct InLive(());

/// A row action's closure, `.run(..)`: one record of `M`, in its `RecordContext`.
pub struct InRowAction<M>(PhantomData<fn() -> M>);

/// A bulk action's closure, `.run_many(..)`: the records come by position, `Vec<M>`.
pub struct InBulkAction<M>(PhantomData<fn() -> M>);

/// A field's action's closure, `.run_form(..)`: the record being edited comes by position,
/// `Option<M>`.
pub struct InFieldAction<M>(PhantomData<fn() -> M>);

/// A resource's `create`: the form for a new record of `M`.
pub struct InCreate<M>(PhantomData<fn() -> M>);

/// A resource's `store`: saving a new record of `M`.
pub struct InStore<M>(PhantomData<fn() -> M>);

/// A resource's `edit`: the form for a record of `M`, in its `RecordContext`.
pub struct InEdit<M>(PhantomData<fn() -> M>);

/// A resource's `update`: saving a record of `M`, in its `RecordContext`.
pub struct InUpdate<M>(PhantomData<fn() -> M>);

/// A resource's `destroy`: deleting a record of `M`, in its `RecordContext`.
pub struct InDestroy<M>(PhantomData<fn() -> M>);

/// Blocks worked out on a visit to the list of `M`, [`Screens::list`](crate::Screens::list), and the
/// condition of a tab over it, [`Table::tab_using`](crate::Table::tab_using).
pub struct InListScreen<M>(PhantomData<fn() -> M>);

/// Blocks worked out on a visit to the page that creates a record of `M`:
/// [`Screens::create`](crate::Screens::create).
pub struct InCreateScreen<M>(PhantomData<fn() -> M>);

/// Blocks worked out on a visit to the page that edits a record of `M`, in its `RecordContext`:
/// [`Screens::edit`](crate::Screens::edit).
pub struct InEditScreen<M>(PhantomData<fn() -> M>);

/// Blocks worked out on a visit to a record's own page, in its `RecordContext`:
/// [`Screens::record`](crate::Screens::record).
pub struct InRecordScreen<M>(PhantomData<fn() -> M>);

/// A handler of the panel's search, [`Panel::search_using`](crate::Panel::search_using): the only
/// state with a [`SearchTerm`](crate::SearchTerm), about no record.
pub struct InSearch(());

/// An argument of a handler that runs in the state `S`: an extractor that fits there. Every
/// type that is the framework's `FromRequestParts<S>` is one, and the panel's contexts are where
/// they make sense.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't be taken by a handler that runs in `{S}`",
    label = "not an extractor here",
    note = "a handler's arguments are extractors, such as `PageContext<User>`, `Inject<Mailer>` or `Authenticated<User>`; \
            `RecordContext<User, Model>` fits only a handler about one record of that model: a row action's `run`, \
            a record's page, a resource's `edit`, `update` and `destroy`, a page form's handler, and the blocks \
            of a resource's edit page and record's page; \
            `Parent<Model>` fits a handler that may be opened from a related list: a resource's `create`, `store`, \
            `edit`, `update` and `destroy`, and an action's closure; `Original<Model>` fits a resource's `create` and `store`"
)]
pub trait Extract<S>: Sized + Send {
    /// The type of user the extractor is written for, which must be the panel's: the panel's
    /// contexts name it, any other extractor doesn't.
    #[doc(hidden)]
    fn user() -> Option<UserType> {
        None
    }

    /// What the extractor takes from the request besides the context, which the panel reads
    /// only for a handler that asks: [`Parent`](crate::Parent) and [`Original`](crate::Original).
    #[doc(hidden)]
    fn need() -> Option<crate::parent::Need> {
        None
    }

    /// Whether it takes the record of the page it is on, which the panel reads for a live block
    /// only when its handler asks.
    #[doc(hidden)]
    fn takes_record() -> bool {
        false
    }

    /// The argument, from the request's parts.
    #[doc(hidden)]
    fn extract(parts: &mut Parts) -> impl Future<Output = laravel::Result<Self>> + Send;
}

/// Each state takes the framework's extractors, as `FromRequestParts` of that state, and the
/// panel's page context. One impl per state rather than one over every `S`: an application may
/// implement `FromRequestParts<S>` for a type of ours with a state of its own, so Rust couldn't
/// rule out an overlap with the contexts' impls; a state of ours is out of its reach.
macro_rules! states {
    ($($state:ident $(<$model:ident>)? = $value:expr;)*) => {
        $(
            #[diagnostic::do_not_recommend]
            impl<T, $($model: 'static)?> Extract<$state$(<$model>)?> for T
            where
                T: FromRequestParts<$state$(<$model>)?> + Send,
                T::Rejection: Into<laravel::Error>,
            {
                async fn extract(parts: &mut Parts) -> laravel::Result<Self> {
                    T::from_request_parts(parts, &$value).await.map_err(Into::into)
                }
            }

            #[diagnostic::do_not_recommend]
            impl<U: PanelUser, $($model: 'static)?> Extract<$state$(<$model>)?> for PageContext<U> {
                fn user() -> Option<UserType> {
                    Some(UserType::of::<U>())
                }

                async fn extract(parts: &mut Parts) -> laravel::Result<Self> {
                    ErasedPage::of(parts)?.typed::<U>()
                }
            }
        )*
    };
}

states! {
    InPage = InPage(());
    InRecordPage<M> = InRecordPage::<M>(PhantomData);
    InPageForm = InPageForm(());
    InLive = InLive(());
    InRowAction<M> = InRowAction::<M>(PhantomData);
    InBulkAction<M> = InBulkAction::<M>(PhantomData);
    InFieldAction<M> = InFieldAction::<M>(PhantomData);
    InCreate<M> = InCreate::<M>(PhantomData);
    InStore<M> = InStore::<M>(PhantomData);
    InEdit<M> = InEdit::<M>(PhantomData);
    InUpdate<M> = InUpdate::<M>(PhantomData);
    InDestroy<M> = InDestroy::<M>(PhantomData);
    InListScreen<M> = InListScreen::<M>(PhantomData);
    InCreateScreen<M> = InCreateScreen::<M>(PhantomData);
    InEditScreen<M> = InEditScreen::<M>(PhantomData);
    InRecordScreen<M> = InRecordScreen::<M>(PhantomData);
    InSearch = InSearch(());
}

/// The states whose handler is about one record of `M`, which its `RecordContext` holds, and a
/// page form's handler, whose form doesn't know its page ([`InPageForm`]); each with what it does
/// to the record, or `None` for a row action, whose permission says.
macro_rules! about_a_record {
    ($($state:ty => $doing:expr),*) => {
        $(
            #[diagnostic::do_not_recommend]
            impl<U: PanelUser, M: Send + Sync + 'static> Extract<$state> for RecordContext<U, M> {
                fn user() -> Option<UserType> {
                    Some(UserType::of::<U>())
                }

                fn takes_record() -> bool {
                    true
                }

                async fn extract(parts: &mut Parts) -> laravel::Result<Self> {
                    ErasedPage::of(parts)?.typed_record::<U, M>($doing)
                }
            }
        )*
    };
}

about_a_record!(
    InRecordPage<M> => Some(Doing::View),
    InRowAction<M> => None,
    InEdit<M> => Some(Doing::Update),
    InUpdate<M> => Some(Doing::Update),
    InDestroy<M> => Some(Doing::Delete),
    InEditScreen<M> => Some(Doing::Update),
    InRecordScreen<M> => Some(Doing::View),
    InPageForm => Some(Doing::View),
    InLive => Some(Doing::View)
);

/// One argument of a handler that runs in `S`, extracted from the request's parts.
///
/// # Errors
///
/// When the extractor rejects the request, such as `Authenticated<User>` a guest.
#[doc(hidden)]
pub async fn extract<T: Extract<S>, S>(parts: &mut Parts) -> laravel::Result<T> {
    T::extract(parts).await
}

//! Navis: an admin panel for [Laravel Rust](https://crates.io/crates/laravel-rust).
//!
//! Add the panel in `src/app.rs` and say who may enter it:
//!
//! ```ignore
//! providers.add(navis::Panel::<User>::new().brand("Harbor Supplies"));
//!
//! impl navis::PanelUser for User {
//!     fn name(&self) -> String { self.name.clone() }
//!     fn email(&self) -> String { self.email.clone() }
//!     fn can_access_panel(&self) -> bool { self.is_admin }
//! }
//! ```
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

/// `when` and `when_some` for a builder, as the framework's query builder has them: a setting
/// that depends on data, without breaking the chain.
macro_rules! conditional {
    () => {
        /// Applies `then` when `condition` holds: `.when(!order.can_ship(), Button::disabled)`.
        /// `then` gives the builder back in the state it got it.
        pub fn when(self, condition: bool, then: impl FnOnce(Self) -> Self) -> Self {
            if condition { then(self) } else { self }
        }

        /// Applies `then` to the value in `value` when there is one:
        /// `.when_some(order.tracking_url(), |button, url| button.link(url))`.
        pub fn when_some<V>(self, value: Option<V>, then: impl FnOnce(Self, V) -> Self) -> Self {
            match value {
                Some(value) => then(self, value),
                None => self,
            }
        }
    };
}

pub mod action;
mod answers;
pub mod block;
pub mod csp;
mod cursor;
mod error_page;
pub mod form;
mod format;
mod html;
mod i18n;
mod icon;
pub mod kind;
mod language;
pub mod look;
mod markdown;
mod menu;
pub mod page;
mod panel;
mod parent;
pub mod record_view;
mod relation;
mod resource;
mod routes;
pub mod screen;
mod shell;
pub mod state;
pub mod table;
pub mod theme;
mod title;
pub mod url;
mod user;
pub mod value;

#[allow(deprecated)]
pub use crate::action::Tone;
pub use crate::action::kind::{BulkAction, FieldAction, RowAction};
pub use crate::action::{Action, Actions, Done, Filled, Notice, Permission, Shown, Values};
pub use crate::block::{InputField, InputForm};
pub use crate::form::{AfterSave, Columns, FileKind, Form, Place};
pub use crate::icon::Icon;
pub use crate::language::Language;
pub use crate::look::{
    Align, ButtonContent, Color, Height, Justify, Length, Look, Screen, Side, Size, Space, Span, Weight, Width,
};
pub use crate::menu::MenuGroup;
pub use crate::page::{Page, PageContext, RecordContext};
pub use crate::panel::{Density, Navigation, NoticePosition, Panel};
pub use crate::parent::{Original, Parent};
pub use crate::record_view::{Empty, LabelPosition, RecordView, ViewStyle};
pub use crate::relation::{RelatedLayout, Relations};
pub use crate::resource::{Operation, Resource};
pub use crate::screen::{Places, Screens};
#[allow(deprecated)]
pub use crate::table::ActionLook;
pub use crate::table::{Complete, Cursor, Direction, PageSize, RowActions, Table, Trigger};
pub use crate::url::PanelAddress;
pub use crate::value::{Dated, Holds, Monetary, Numerical, Textual, Timed, Uploaded, WholeNumber};
/// What a page and other code of the panel return: the framework's own result.
pub use laravel::Result;
pub use navis_macros::{Fields, page, resource};

/// The cards and related lists under a record's page ([`Relations`]), what they take, and the
/// states of their chain ([`cursor`](relations::cursor)).
pub mod relations {
    pub use crate::relation::cursor;
    pub use crate::relation::{CardOf, ListOf, RelatedLayout, Relations};
}

/// What the code written by `#[navis::resource]` uses. Not for applications.
#[doc(hidden)]
pub mod __private {
    pub use crate::form::json::AsJson;
    pub use crate::form::probe::{Field, fields};
    pub use crate::form::upload::{StoredPaths, Taken, UploadField, Uploads};
    #[allow(deprecated)]
    pub use crate::menu::group_named;
    #[allow(deprecated)]
    pub use crate::page::submit_key;
    pub use crate::page::{
        ErasedPage, PageRegistration, SubmitHandler, handler_parts, page_context, submit, with_record,
    };
    pub use crate::page::{page_allowed, record_allowed};
    pub use crate::parent::{Need, NeedOfAnything, NeedOfExtractor, NeedProbe};
    pub use crate::relation::{Probe, RelationSpec, ToMany, ToModel, ToMorph};
    pub use crate::resource::{
        Access, Allowance, Checked, CreateArgument, Links, Operation, Queries, Registration, Relating, StartValues,
        SyncKeys, UpdateArgument, Writes, start_values,
    };
    pub use crate::state::extract;
    pub use crate::user::UserType;
    pub use inventory;
    pub use laravel::Result;
    pub use laravel::axum::http::request::Parts;
    pub use laravel::db::Builder;
    pub use laravel::http::Request;
    pub use laravel::model::{CreateBuilder, Model, UpdateBuilder};
    pub use laravel::validation::ValidationError;

    /// The answer of a resource without a form to a request to save one.
    pub fn not_found() -> laravel::Error {
        laravel::abort(404)
    }

    /// The records of `base` among those of `scoped`, the resource's own scope: a relation's
    /// query keeps to its parent's records however the resource's `fn query` starts.
    pub fn within<M: Model>(base: Builder<M>, scoped: Builder<M>) -> Builder<M> {
        let key = M::META.key.name();
        // Named with its table: a relation's query may join another that has the column.
        base.filter(laravel::db::col(format!("{}.{key}", M::META.table)).is_in(scoped.select_column(key)))
    }

    /// The error of a resource's `destroy` called without what it takes its arguments from.
    pub fn destroy_outside_the_panel() -> laravel::Error {
        laravel::Error::msg("Navis: a resource's `destroy` runs only from the panel's delete")
    }

    /// The answer when no user of the resource's query's type is signed in.
    pub fn forbidden() -> laravel::Error {
        laravel::abort(403)
    }
}
pub use crate::user::PanelUser;
/// An ISO 4217 currency, for money columns and fields: [`Currency::USD`], [`Currency::UAH`].
pub use iso_currency::Currency;

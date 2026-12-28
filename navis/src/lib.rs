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
mod allowed;
mod answers;
mod any_record;
pub mod auth;
mod bell;
pub mod block;
mod commands;
pub mod csp;
mod cursor;
mod encrypted;
mod error_page;
pub mod form;
mod format;
mod html;
mod i18n;
mod icon;
mod import;
pub mod kind;
mod language;
pub mod look;
mod markdown;
mod menu;
mod morph;
pub mod page;
mod panel;
mod parent;
mod plugin;
mod progress;
pub mod record_view;
mod refusal;
mod relation;
mod resource;
mod routes;
mod saved_views;
pub mod screen;
mod search;
mod shell;
pub mod state;
pub mod table;
pub mod testing;
pub mod theme;
mod title;
mod two_factor;
pub mod url;
mod user;
pub mod value;
mod window;

pub use crate::action::kind::{BulkAction, FieldAction, RowAction};
pub use crate::action::{Action, ActionName, Actions, Done, Filled, Notice, Permission, Shown, Values};
pub use crate::any_record::{AnyRecord, RecordPage, Records};
pub use crate::block::{InputField, InputForm};
pub use crate::commands::NewUser;
pub use crate::form::{AfterSave, Columns, FileKind, Form, Place, RowForm, SplitKey};
pub use crate::icon::Icon;
pub use crate::import::Import;
pub use crate::kind::FilterValue;
pub use crate::language::Language;
pub use crate::look::{
    Align, ButtonContent, Color, Height, Justify, Length, Look, Screen, Side, Size, Space, Span, Weight, Width,
};
pub use crate::menu::{MenuGroup, MenuItem, MenuParent};
pub use crate::morph::MorphKind;
pub use crate::page::{Page, PageContext, PanelPage, RecordContext};
pub use crate::panel::{Density, Navigation, NoticePosition, Panel};
pub use crate::parent::{Original, Parent};
pub use crate::plugin::{Extension, Plugin};
pub use crate::record_view::{Empty, LabelPosition, RecordView, ViewStyle};
pub use crate::relation::{RelatedLayout, Relations};
pub use crate::resource::{Adjust, Operation, PanelResource, Resource};
pub use crate::screen::{Places, Screens};
pub use crate::search::{SearchResult, SearchTerm};
pub use crate::table::{
    AllRows, CanFilter, CanGroup, CanSearch, CanSort, CanTab, CanTotal, Complete, Cursor, Direction, PageSize,
    RowActions, Rows, Table, TableAsk, TableData, TableFooter, TableRow, Trigger,
};
pub use crate::url::PanelAddress;
pub use crate::value::{Dated, FilePath, Holds, Monetary, Numerical, Ranged, Textual, Timed, Uploaded, WholeNumber};
pub use crate::window::Window;
/// What a page and other code of the panel return: the framework's own result.
pub use laravel::Result;
pub use navis_macros::{Fields, TableRow, page, resource, table_data};

/// The cards and related lists under a record's page ([`Relations`]), what they take, and the
/// states of their chain ([`cursor`](relations::cursor)).
pub mod relations {
    pub use crate::relation::cursor;
    pub use crate::relation::{CardOf, ListOf, RelatedLayout, Relations};
}

/// What the code written by `#[navis::resource]` uses. Not for applications.
#[doc(hidden)]
pub mod __private {
    pub use crate::any_record::any_record_allowed;
    pub use crate::form::probe::{Field, fields};
    pub use crate::form::upload::{StoredPaths, Taken, UploadField, Uploads};
    pub use crate::form::{FieldsCheck, validated};
    pub use crate::menu::{MenuEntry, page_entry};
    pub use crate::page::{
        ErasedPage, OwnPage, PageRegistration, SubmitHandler, handler_parts, page_context, with_record,
    };
    pub use crate::page::{page_allowed, record_allowed};
    pub use crate::parent::{Need, NeedOfAnything, NeedOfExtractor, NeedProbe};
    pub use crate::refusal::{Answer, decided};
    pub use crate::relation::{Probe, RelationSpec, RowList, ToMany, ToModel, ToMorph};
    pub use crate::resource::{
        Access, Allowance, Checked, CreateArgument, Links, Operation, Queries, Registration, Relating, StartValues,
        SyncKeys, UpdateArgument, Writes, start_values,
    };
    pub use crate::state::extract;
    pub use crate::table::{DataRegistration, TableOf, ValueFilters};
    pub use crate::testing::{HasForm, NewRecord, SentAs, StoredRecord};
    pub use crate::user::UserType;
    pub use inventory;
    pub use laravel::Result;
    pub use laravel::axum::http::request::Parts;
    pub use laravel::db::Builder;
    pub use laravel::http::Request;
    pub use laravel::model::{__value, Column, CreateBuilder, Field as RowField, Model, UpdateBuilder};
    pub use laravel::validation::{InvalidInput, ValidationError};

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
pub use crate::auth::VerifiesEmail;
pub use crate::user::PanelUser;
/// An ISO 4217 currency, for money columns and fields: [`Currency::USD`], [`Currency::UAH`].
pub use iso_currency::Currency;

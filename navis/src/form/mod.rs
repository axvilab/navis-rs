//! Forms: creating and editing a record.
//!
//! A resource gets a form by naming the struct that fills its model:
//! `#[navis::resource(input = StoreProduct)]`, where `StoreProduct` is the application's own
//! `#[laravel::input(fills = Product)]`. The form has a field for each field of the struct, the
//! struct's validation decides what may be saved, and the model is written through the struct,
//! so nothing the struct doesn't name can be set.
//!
//! The form arrives generated from the struct. A resource changes it in `fn form`, naming a
//! field by the model's column of the same name; the methods that follow change that field:
//!
//! ```ignore
//! fn form(form: Form<Product>) -> Form<Product> {
//!     form.field(Product::price_cents).label("Price").helper("In cents.")
//!         .section("Description")
//!         .field(Product::description).textarea().wide()
//! }
//! ```

pub(crate) mod json;
pub(crate) mod probe;
pub(crate) mod upload;

use std::any::Any;
use std::marker::PhantomData;
use std::sync::Arc;

use laravel::db::Builder;
use laravel::model::{Column, IntoHas, Model};
use laravel::time::tz::TimeZone;
use serde::Serialize;

use self::probe::{Field, FieldKind};
use crate::Currency;
use crate::action::{Action, Run, Spec};
use crate::format::Formats;
use crate::i18n::Names;
use crate::icon::Icon;
use crate::relation::{Related, RelationKind, RelationSpec};
use crate::resource::words;
use crate::table::cell::{self, Scalar};
use crate::table::list::Choice;
use crate::table::{ColumnSpec, Marks};

mod build;
mod options;
mod spec;
mod values;
mod view;

pub(crate) use self::spec::*;
pub(crate) use self::values::*;
pub(crate) use self::view::*;

/// Where a form opens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Place {
    /// A page of its own.
    #[default]
    Page,
    /// A window over the table, which stays where it was.
    Modal,
    /// A panel that slides in from the side, the full height of the window.
    Drawer,
}

/// Where a form goes once it is saved: set for the panel
/// ([`Panel::after_create`](crate::Panel::after_create),
/// [`Panel::after_update`](crate::Panel::after_update)) or a form ([`Form::after_create`],
/// [`Form::after_update`]), the form's winning.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum AfterSave {
    /// Back where the form was opened from: the table, a record's page, a related list.
    #[default]
    Back,
    /// The record's own page; back, as [`AfterSave::Back`], when records have none or the user
    /// may not see this one there.
    View,
    /// The record's edit form; back, as [`AfterSave::Back`], when the user may not change it.
    Edit,
}

/// How many columns a form lays its fields out in, and how many a field spans: set for the
/// panel ([`Panel::form_columns`](crate::Panel::form_columns), two by default), a form
/// ([`Form::columns`]), a section, or a field ([`Form::span`]), the nearest winning. On a narrow
/// window every form is one column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Columns {
    One,
    #[default]
    Two,
    Three,
    Four,
}

impl Columns {
    /// The number of columns.
    pub const fn count(self) -> u8 {
        match self {
            Self::One => 1,
            Self::Two => 2,
            Self::Three => 3,
            Self::Four => 4,
        }
    }
}

impl Place {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Modal => "modal",
            Self::Drawer => "drawer",
        }
    }
}

/// A kind of file an upload field offers to choose, written into its `accept` attribute.
///
/// More kinds will be built in, so a `match` on it needs a `_` arm.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum FileKind {
    /// Any picture: `image/*`.
    Image,
    /// Any video: `video/*`.
    Video,
    /// Any sound: `audio/*`.
    Audio,
    /// A PDF document.
    Pdf,
    /// Plain text.
    Text,
    /// Values separated by commas.
    Csv,
    /// A ZIP, 7z, RAR, tar or gzip archive.
    Archive,
    /// Another MIME type (`application/x-foo`, `model/*`) or extension (`.docx`), as written.
    /// Make one with [`FileKind::custom`].
    Custom(String),
}

impl FileKind {
    /// Another kind of file: a MIME type such as `application/x-foo` or `model/*`, or an
    /// extension such as `.docx`.
    pub fn custom(kind: impl Into<String>) -> Self {
        Self::Custom(kind.into().trim().to_lowercase())
    }

    /// The kind as the `accept` attribute lists it.
    pub(crate) fn accept(&self) -> &str {
        match self {
            Self::Image => "image/*",
            Self::Video => "video/*",
            Self::Audio => "audio/*",
            Self::Pdf => ".pdf,application/pdf",
            Self::Text => ".txt,text/plain",
            Self::Csv => ".csv,text/csv",
            Self::Archive => ".zip,.7z,.rar,.tar,.gz,application/zip",
            Self::Custom(written) => written,
        }
    }

    /// Whether `written` is a MIME type (`type/subtype`, the subtype maybe `*`) or an extension
    /// (`.` and letters or digits).
    fn is_well_formed(written: &str) -> bool {
        let token = |part: &str| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '+' | '.' | '_'))
        };
        if let Some(extension) = written.strip_prefix('.') {
            return !extension.is_empty() && extension.chars().all(|c| c.is_ascii_alphanumeric());
        }
        match written.split_once('/') {
            Some((kind, sub)) => token(kind) && (sub == "*" || token(sub)),
            None => false,
        }
    }
}

/// The definition of a resource's form. See the [module](self) for how it is written.
pub struct Form<M: Model> {
    fields: Vec<FieldSpec>,
    /// Blocks waiting for the field named next; at the form's end when none follows.
    blocks: Vec<crate::block::Block>,
    /// The field being described: the last one named.
    current: Option<usize>,
    /// A section announced with [`section`](Self::section), waiting for its first field.
    pending_section: Option<(String, Option<String>, Option<Columns>)>,
    /// The form's columns, when it sets them; the panel's otherwise.
    columns: Option<Columns>,
    /// Whether its pickers create related records and change the picked one, when the form
    /// says; the panel's otherwise.
    creatable: Option<bool>,
    editable: Option<bool>,
    /// Whether a click beside its dialog closes it, and whether leaving it with changes asks
    /// first, when the form says; the panel's otherwise.
    click_away: Option<bool>,
    unsaved: Option<bool>,
    create_in: Place,
    edit_in: Place,
    /// Where it goes once saved, when the form says; the panel's otherwise.
    after_create: Option<AfterSave>,
    after_update: Option<AfterSave>,
    /// Whether the form for a new record offers "Create & create another".
    create_another: bool,
    /// Buttons in fields' boxes that run actions.
    affixes: Vec<Affix<M>>,
    /// The relations the resource names, which [`field`](Self::field) may name a field by;
    /// `None` for an action's form, which edits no record's relations.
    relations: Option<Vec<RelationSpec>>,
    /// The fields only the form for a new record has, and those only the form for a record
    /// has, when the resource saves them through two input structs.
    create_only: Vec<&'static str>,
    edit_only: Vec<&'static str>,
    model: PhantomData<fn() -> M>,
}

/// What [`Form::field`] takes: a column of the model, `Post::title`, or a relation of the model
/// the resource lists in `relations(..)`, `Post::author`. `K` tells the two apart and is never
/// written.
pub trait FieldOf<M: Model, K> {
    /// The input struct's field it names, and the label the field gets unless it has one.
    #[doc(hidden)]
    fn field(self, relations: Option<&[RelationSpec]>) -> Result<(&'static str, Option<String>), String>;
}

/// Tells [`FieldOf`] a column of the model.
pub struct ByColumn<T>(PhantomData<fn() -> T>);

/// Tells [`FieldOf`] a relation of the model.
pub struct ByRelation;

impl<M: Model, T> FieldOf<M, ByColumn<T>> for Column<M, T> {
    fn field(self, _relations: Option<&[RelationSpec]>) -> Result<(&'static str, Option<String>), String> {
        Ok((self.name(), None))
    }
}

impl<M: Model, F: IntoHas<M> + 'static> FieldOf<M, ByRelation> for F {
    fn field(self, relations: Option<&[RelationSpec]>) -> Result<(&'static str, Option<String>), String> {
        let Some(relations) = relations else {
            return Err("names a relation, which only a resource's own form picks from; name the input's field with `field_named(..)`".into());
        };
        let Some(relation) = RelationSpec::find(relations, std::any::TypeId::of::<F>()) else {
            return Err("names a relation its resource doesn't list; name it in the attribute: `relations(..)`".into());
        };
        match relation.kind {
            RelationKind::BelongsTo { foreign_key, .. } => Ok((foreign_key, Some(words(relation.name)))),
            RelationKind::ManyToMany { synced: true, .. } => Ok((relation.name, None)),
            _ => Err(format!(
                "names `{}`, which is neither a belongs-to nor a many-to-many in `sync(..)`: a field holds the key a belongs-to sets, or the keys a many-to-many links to",
                relation.name
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::FileKind;

    #[test]
    fn file_kinds_are_written_as_the_accept_attribute_reads_them() {
        assert_eq!(FileKind::Image.accept(), "image/*");
        assert_eq!(FileKind::Pdf.accept(), ".pdf,application/pdf");
        assert_eq!(FileKind::custom(" Application/X-Foo ").accept(), "application/x-foo");
        for written in ["application/x-foo", "model/*", "application/vnd.ms-excel", ".docx"] {
            assert!(FileKind::is_well_formed(written), "{written}");
        }
        for written in [
            "",
            ".",
            "pdf",
            "image/",
            "/x",
            "*/*x",
            "image/png,.pdf",
            ".do cx",
            "a/b\"\"",
        ] {
            assert!(!FileKind::is_well_formed(written), "{written}");
        }
    }
}

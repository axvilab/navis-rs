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
//!         .field(StoreProduct::photo).accept(FileKind::Image)
//! }
//! ```
//!
//! A field's option follows its field, and an option about a kind of value takes only a field
//! of that kind ([`cursor`]): `.textarea()` a field of text, `.money_minor(..)` one of whole
//! numbers. A file field is named through the input struct, whose field holds the
//! `UploadedFile`: `#[derive(navis::Fields)]` on it gives `StoreProduct::photo`.
//!
//! An action's form is the same [`Form`], of the action's input struct: `Form<Product, C,
//! Restock>`. It names only that struct's fields, `.field(Restock::note)`, and has none of the
//! options only a resource's form has ([`ResourceForm`]).

pub(crate) mod probe;
pub(crate) mod upload;

use std::any::{Any, TypeId};
use std::marker::PhantomData;
use std::sync::Arc;

use laravel::db::Builder;
use laravel::http::Request;
use laravel::model::{Column, IntoHas, JoinItem, ManyToMany, Model, Morph};
use laravel::time::tz::TimeZone;
use serde::Serialize;

use self::probe::{Field, ValueShape};
use crate::Currency;
use crate::action::Spec;
use crate::action::kind::FieldAction;
use crate::allowed::Rules;
use crate::block::InputField;
use crate::format::Formats;
use crate::i18n::{Label, Names};
use crate::icon::Icon;
use crate::kind::{Control, Drawn, FieldContext};
use crate::relation::{Related, RelationKind, RelationSpec};
use crate::resource::{short_name, words};
use crate::table::cell::{self, CellValue};
use crate::table::list::Choice;
use crate::table::{ByJoin, ByMorph, ByQuery, ColumnSpec, Marks, listed};

mod build;
mod carry;
mod cells;
mod condition;
pub mod cursor;
mod depends;
mod options;
mod precognition;
mod rows;
mod section;
mod spec;
mod split_key;
mod typed;
mod values;
mod view;

pub use split_key::SplitKey;

use self::condition::empty_list;
pub(crate) use self::condition::{Condition, From, WhenView, draws, hidden};
pub use self::cursor::{
    AfterSetting, BelongsToCursor, Complete, Cursor, FieldCursor, NoItem, NotSection, OnBelongsToField, OnField,
    OnFieldset, OnManyToManyField, OnMorphField, OnSection, OnStep, OnTab, PickerCursor, SectionCursor, StartsFieldset,
    StartsSection, StartsStep, StartsTab, TabCursor, TakesColumns, TakesDescription,
};
pub(crate) use self::depends::{Depends, Offers, Wait, WaitView};
pub use self::precognition::{FieldsCheck, check_fields, validated};
pub(crate) use self::precognition::{FormCheck, Unchanged};
pub(crate) use self::rows::{FormRows, RowField, RowFields, RowView, RowsView, own_row};
pub use self::rows::{Row, RowForm};
pub(crate) use self::section::*;
pub(crate) use self::spec::*;
pub(crate) use self::typed::typed;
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

/// The definition of a resource's form, or of an action's. See the [module](self) for how it is
/// written.
///
/// `C` is the item the chain is on ([`cursor`]): a field's options exist only after a field,
/// an option about a kind of value only after a field of that kind, and a section's only right
/// after the section. `I` is what the form saves through: [`ResourceInputs`] for a resource's
/// form, the action's input struct for an action's.
pub struct Form<M: Model, C = NoItem, I = ResourceInputs> {
    /// What the definition holds so far, whatever item the chain is on.
    spec: FormSpec<M>,
    /// The item the chain is on, and what the form saves through: markers, nothing at run time.
    cursor: PhantomData<fn() -> (C, I)>,
}

/// What a resource's form saves through: the resource's input structs, one for both forms or
/// `store`'s and `update`'s. Its fields are named by the model's columns, the relations the
/// resource lists, or the input structs' fields.
pub struct ResourceInputs;

/// What a form saves through, when it is a resource's: an option only a resource's form has
/// asks for it, so on an action's form it doesn't compile.
#[diagnostic::on_unimplemented(
    message = "only a resource's form has this option, but this is the form of `{Self}`, an action's input",
    label = "not an option of an action's form",
    note = "an action's form draws its input's fields in the action's own dialog or page and saves no record: where it opens, where it goes once saved, its pickers' buttons, a block among its fields, a field's place in the two forms and a field's action belong to a resource's form; say it in a field's `.helper(..)` or the action's `.confirm(..)`, `.window(..)` or `.open_in(..)`"
)]
pub trait ResourceForm {}

#[diagnostic::do_not_recommend]
impl ResourceForm for ResourceInputs {}

/// What a form's definition holds, as the panel keeps it. Every option's work is done here,
/// once per model; [`Form`] only adds the cursor, so its methods stay one line each.
pub(crate) struct FormSpec<M: Model> {
    fields: Vec<FieldSpec>,
    /// Blocks waiting for the field named next; at the form's end when none follows.
    blocks: Vec<crate::block::Block>,
    /// The field being described: the last one named.
    current: Option<usize>,
    /// The form's columns, and a section announced with [`section`](Form::section), waiting for
    /// its first field.
    sections: Sections,
    /// Whether its pickers create related records and change the picked one, when the form
    /// says; the panel's otherwise.
    creatable: Option<bool>,
    editable: Option<bool>,
    /// Whether a click beside its dialog closes it, and whether leaving it with changes asks
    /// first, when the form says; the panel's otherwise.
    click_away: Option<bool>,
    unsaved: Option<bool>,
    /// Whether its fields are checked as they are filled in, when the form says; the panel's
    /// otherwise.
    precognitive: Option<bool>,
    create_in: Place,
    edit_in: Place,
    /// How the window both forms open in looks, when the form says.
    window: Option<crate::Window>,
    /// Where it goes once saved, when the form says; the panel's otherwise.
    after_create: Option<AfterSave>,
    after_update: Option<AfterSave>,
    /// Whether the form for a new record offers "Create & create another".
    create_another: bool,
    /// Buttons in fields' boxes that run actions.
    affixes: Vec<Affix<M>>,
    /// The relations the resource names, which [`field`](Form::field) may name a field by;
    /// `None` for an action's form, which edits no record's relations.
    relations: Option<Vec<RelationSpec>>,
    /// The input structs the form saves through, by type name: a field named through one of
    /// them, `StoreProduct::photo`, must be theirs.
    inputs: Vec<&'static str>,
    /// The fields only the form for a new record has, and those only the form for a record
    /// has, when the resource saves them through two input structs.
    create_only: Vec<&'static str>,
    edit_only: Vec<&'static str>,
}

impl<M: Model, C, I> Form<M, C, I> {
    /// The definition `spec`, its chain on the item `C`.
    #[inline]
    pub(crate) const fn at(spec: FormSpec<M>) -> Self {
        Self {
            spec,
            cursor: PhantomData,
        }
    }

    /// The same form, its chain on no item.
    pub(crate) fn settled(self) -> Form<M, NoItem, I> {
        Form::at(self.spec)
    }

    /// The finished form, as the panel keeps it.
    pub(crate) fn finished(self) -> FormSpec<M> {
        self.spec.with_whole_morphs()
    }
}

impl<M: Model, C: Cursor, I> Form<M, C, I> {
    /// A setting of the whole form: `set` changes it, and the chain leaves the item it was on.
    #[inline]
    fn setting(mut self, set: impl FnOnce(&mut FormSpec<M>)) -> Form<M, C::Settled, I> {
        set(&mut self.spec);
        Form::at(self.spec)
    }
}

/// What [`Form::field`] takes, on a form that saves through `I`. A resource's form
/// ([`ResourceInputs`]) takes a column of the model, `Post::title`; a relation of the model the
/// resource lists in `relations(..)`, `Post::author`; or a field of the input struct,
/// `StorePost::cover`, which `#[derive(navis::Fields)]` names. An action's form takes a field of
/// its own input struct only, `Restock::note`. `K` tells them apart and is never written.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a field this form can name",
    label = "not a field of this form",
    note = "an action's form names a field of the action's input struct, `.field(Restock::note)`, with `#[derive(navis::Fields)]` on the struct; a resource's form names a column of its model, `.field(Product::name)`, a relation it lists in `relations(..)`, or a field of its input struct"
)]
pub trait FieldOf<M: Model, I, K> {
    /// The state of the form's chain once it is named.
    type Cursor: Cursor;

    /// The input struct's field it names, and the label the field gets unless it has one;
    /// `relations` are the resource's, and `inputs` the type names of the input structs the
    /// form saves through.
    #[doc(hidden)]
    fn field(
        self,
        relations: &[RelationSpec],
        inputs: &[&'static str],
    ) -> Result<(&'static str, Option<String>), String>;
}

/// Tells [`FieldOf`] a column of the model.
pub struct ByColumn<T>(PhantomData<fn() -> T>);

/// Tells [`FieldOf`] a field of a resource's input struct, holding values of `V`.
pub struct ByInputField<V>(PhantomData<fn() -> V>);

/// Tells [`FieldOf`] a field of an action's own input struct, holding values of `V`.
pub struct ByOwnField<V>(PhantomData<fn() -> V>);

#[diagnostic::do_not_recommend]
impl<M: Model, T> FieldOf<M, ResourceInputs, ByColumn<T>> for Column<M, T> {
    type Cursor = OnField<T>;

    fn field(
        self,
        _relations: &[RelationSpec],
        _inputs: &[&'static str],
    ) -> Result<(&'static str, Option<String>), String> {
        Ok((self.name(), None))
    }
}

// A resource may save through two input structs, `store`'s and `update`'s, so the form's type
// can't name "its" input: a field of another struct is checked at start.
#[diagnostic::do_not_recommend]
impl<M: Model, J, V> FieldOf<M, ResourceInputs, ByInputField<V>> for InputField<J, V> {
    type Cursor = OnField<V>;

    fn field(
        self,
        _relations: &[RelationSpec],
        inputs: &[&'static str],
    ) -> Result<(&'static str, Option<String>), String> {
        let input = std::any::type_name::<J>();
        if inputs.contains(&input) {
            return Ok((self.name(), None));
        }
        let field = format!("`{}::{}`", short_name(input), self.name());
        if inputs.is_empty() {
            return Err(format!(
                "names {field}, a field of an input struct, which only a form takes; name the model's column"
            ));
        }
        let saved: Vec<String> = inputs.iter().map(|name| format!("`{}`", short_name(name))).collect();
        let which = if saved.len() == 1 { "that struct" } else { "one of them" };
        Err(format!(
            "names {field}, but it saves through {}; name a field of {which}",
            saved.join(" and ")
        ))
    }
}

// An action's form saves through one input struct, its type `I`: only a field of it compiles.
#[diagnostic::do_not_recommend]
impl<M: Model, I, V> FieldOf<M, I, ByOwnField<V>> for InputField<I, V> {
    type Cursor = OnField<V>;

    fn field(
        self,
        _relations: &[RelationSpec],
        _inputs: &[&'static str],
    ) -> Result<(&'static str, Option<String>), String> {
        Ok((self.name(), None))
    }
}

#[diagnostic::do_not_recommend]
impl<M: Model, N: Model, F: Fn(&M) -> Builder<N> + Copy + Send + Sync + 'static> FieldOf<M, ResourceInputs, ByQuery<N>>
    for F
{
    type Cursor = OnBelongsToField<N>;

    fn field(
        self,
        relations: &[RelationSpec],
        _inputs: &[&'static str],
    ) -> Result<(&'static str, Option<String>), String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        match relation.kind {
            RelationKind::BelongsTo { foreign_key, .. } => Ok((foreign_key, Some(words(relation.name)))),
            // A has-many whose records the form writes.
            RelationKind::Owned { .. } if relation.rows.is_some() => Ok((relation.name, None)),
            _ => Err(format!(
                "names `{}`, which isn't a belongs-to: a field holds the key a belongs-to sets, the keys a many-to-many in `sync(..)` links to, or the records a has-many in `rows(..)` writes",
                relation.name
            )),
        }
    }
}

#[diagnostic::do_not_recommend]
impl<M, N, J, F> FieldOf<M, ResourceInputs, ByJoin<N, J>> for F
where
    M: Model,
    N: Model,
    J: JoinItem<N>,
    F: Fn(&M) -> ManyToMany<M, N, J> + Copy + Send + Sync + 'static,
{
    type Cursor = OnManyToManyField<N>;

    fn field(
        self,
        relations: &[RelationSpec],
        _inputs: &[&'static str],
    ) -> Result<(&'static str, Option<String>), String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        match relation.kind {
            RelationKind::ManyToMany { synced: true, .. } => Ok((relation.name, None)),
            _ => Err(format!(
                "names `{}`, a many-to-many not in `sync(..)`: name it there for the form to pick its links, or list it under the record",
                relation.name
            )),
        }
    }
}

#[diagnostic::do_not_recommend]
impl<M, E, F> FieldOf<M, ResourceInputs, ByMorph<E>> for F
where
    M: Model,
    E: Morph,
    F: IntoHas<M, Related = E> + 'static,
{
    type Cursor = OnMorphField<E>;

    fn field(
        self,
        relations: &[RelationSpec],
        _inputs: &[&'static str],
    ) -> Result<(&'static str, Option<String>), String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        match relation.kind {
            RelationKind::MorphTo { id_column, .. } => Ok((id_column, Some(words(relation.name)))),
            _ => Err(format!("names `{}`, which isn't a morph-to", relation.name)),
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

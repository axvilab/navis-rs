//! A record's own page: its values, read only, laid out like its form, with the cards and
//! related lists of its edit page under them.
//!
//! ```ignore
//! fn view(view: RecordView<Order>) -> RecordView<Order> {
//!     view.open_in(Place::Drawer)
//!         .section("Order")
//!         .detail(Order::number)
//!         .detail(Order::customer)
//!         .detail(Order::total_cents).label("Total")
//! }
//! ```
//!
//! Without `fn view` the page shows the form's fields in the form's sections and columns, or,
//! for a resource without a form, the table's columns. A value looks as the table shows it
//! (money, dates, badges, booleans, related records as links), and a field the table has no
//! column of as its kind asks: Markdown as formatted text, lists as chips, files as pictures.

use std::any::TypeId;
use std::marker::PhantomData;

use laravel::db::Builder;
use laravel::model::{Column, IntoHas, JoinItem, ManyToMany, Model, Morph};
use serde::Serialize;

use crate::Currency;
use crate::form::{ByColumn, Columns, FieldOf, FieldView, Place, ResourceInputs};
use crate::i18n::Names;
use crate::icon::Icon;
use crate::kind::{
    BadgeKind, ColumnKind, DateKind, DateTimeKind, ImageKind, MinorMoneyKind, MoneyKind, NumberKind, Shows, SinceKind,
    SwatchKind, TimeKind,
};
use crate::look::Span;
use crate::page::PageContext;
use crate::relation::{RelationKind, RelationSpec};
use crate::resource::words;
use crate::table::cell::Cell;
use crate::table::{ByJoin, ByMorph, ByQuery, Color, listed, row_text};
use crate::user::PanelUser;
use crate::value::{Dated, FilePath, Numerical, Textual, Timed, WholeNumber};
use crate::window::Window;

pub mod cursor;
mod spec;

pub use self::cursor::{
    AfterSetting, Complete, Cursor, DetailCursor, ImageCursor, NoItem, NotSection, OnDetail, OnFieldset, OnImage,
    OnManyToManyDetail, OnSection, OnTab, PageOrDetail, SectionCursor, SingleValueCursor, StartsFieldset,
    StartsSection, StartsTab, TakesColumns,
};
pub(crate) use self::spec::*;

/// Where a value's label sits on a record's page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum LabelPosition {
    /// Above the value.
    #[default]
    Above,
    /// Beside the value, on its line.
    Inline,
    /// Not shown; screen readers still read it.
    Hidden,
}

impl LabelPosition {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Above => "above",
            Self::Inline => "inline",
            Self::Hidden => "hidden",
        }
    }
}

/// What a record's page does with a value the record doesn't hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Empty {
    /// Shows it with its placeholder, a dash unless [`RecordView::placeholder`] says.
    #[default]
    Placeholder,
    /// Leaves it out, and a section whose values are all empty too.
    Hide,
}

/// How a record's own page shows its values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum ViewStyle {
    /// Each value as the table shows it, a name and its value, laid out like the form.
    #[default]
    Details,
    /// The record's edit form with every control disabled and nothing to save.
    DisabledForm,
}

/// The layout of a resource's record page; `docs/record-pages.md` in the repository is the guide.
///
/// `C` is the item the chain is on ([`cursor`]): a detail's options exist only after a detail,
/// those that dress one value only after a detail of one value, and a section's only right after
/// the section.
pub struct RecordView<M: Model, C = NoItem> {
    /// What the definition holds so far, whatever item the chain is on.
    spec: RecordViewSpec<M>,
    /// The item the chain is on: a marker, nothing at run time.
    cursor: PhantomData<fn() -> C>,
}

impl<M: Model> RecordView<M> {
    pub(crate) fn generated(relations: Vec<RelationSpec>) -> Self {
        Self::at(RecordViewSpec::generated(relations))
    }
}

impl<M: Model, C> RecordView<M, C> {
    conditional!();

    /// The definition `spec`, its chain on the item `C`.
    #[inline]
    const fn at(spec: RecordViewSpec<M>) -> Self {
        Self {
            spec,
            cursor: PhantomData,
        }
    }

    /// The finished page, as the panel keeps it.
    pub(crate) fn finished(self) -> RecordViewSpec<M> {
        self.spec
    }
}

/// What [`RecordView::detail`] takes: a column of the model, `Order::number`; a belongs-to the
/// resource lists in `relations(..)`, `Order::customer`; a morph-to it lists, `Comment::commentable`;
/// a many-to-many in `sync(..)`,
/// `Order::tags`; or a has-many in `rows(..)`, `Order::lines`. `K` tells them apart and is never written.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a value a record's page can show",
    label = "not a detail of this page",
    note = "a detail is a column of the model, `.detail(Order::number)`, a belongs-to the resource lists in `relations(..)`, `.detail(Order::customer)`, or a many-to-many in `sync(..)`; a field of an input struct is the form's"
)]
pub trait DetailOf<M: Model, K> {
    /// The state of the page's chain once it is named.
    type Cursor: Cursor;

    /// The value it names, and the label it gets unless it has one; `relations` are the
    /// resource's.
    #[doc(hidden)]
    fn detail(self, relations: &[RelationSpec]) -> Result<(&'static str, Option<String>), String>;
}

#[diagnostic::do_not_recommend]
impl<M: Model, T> DetailOf<M, ByColumn<T>> for Column<M, T> {
    type Cursor = OnDetail<T>;

    fn detail(self, _relations: &[RelationSpec]) -> Result<(&'static str, Option<String>), String> {
        Ok((self.name(), None))
    }
}

// A relation whose method returns a query may be a has-many too: its type is a belongs-to's, so
// the page checks at start that the relation it names is a belongs-to, as a form does.
#[diagnostic::do_not_recommend]
impl<M: Model, N: Model, F: Fn(&M) -> Builder<N> + Copy + Send + Sync + 'static> DetailOf<M, ByQuery<N>> for F {
    type Cursor = OnDetail<N>;

    fn detail(self, relations: &[RelationSpec]) -> Result<(&'static str, Option<String>), String> {
        FieldOf::<M, ResourceInputs, ByQuery<N>>::field(self, relations, &[])
    }
}

#[diagnostic::do_not_recommend]
impl<M, N, J, F> DetailOf<M, ByJoin<N, J>> for F
where
    M: Model,
    N: Model,
    J: JoinItem<N>,
    F: Fn(&M) -> ManyToMany<M, N, J> + Copy + Send + Sync + 'static,
{
    type Cursor = OnManyToManyDetail<N>;

    fn detail(self, relations: &[RelationSpec]) -> Result<(&'static str, Option<String>), String> {
        FieldOf::<M, ResourceInputs, ByJoin<N, J>>::field(self, relations, &[])
    }
}

#[diagnostic::do_not_recommend]
impl<M, E, F> DetailOf<M, ByMorph<E>> for F
where
    M: Model,
    E: Morph,
    F: IntoHas<M, Related = E> + 'static,
{
    type Cursor = OnDetail<E>;

    fn detail(self, relations: &[RelationSpec]) -> Result<(&'static str, Option<String>), String> {
        let relation = listed(relations, TypeId::of::<F>())?;
        match relation.kind {
            RelationKind::MorphTo { id_column, .. } => Ok((id_column, Some(words(relation.name)))),
            _ => Err(format!("names `{}`, which isn't a morph-to", relation.name)),
        }
    }
}

impl<M: Model, C: Cursor> RecordView<M, C> {
    /// A setting of the whole page: `set` changes it, and the chain leaves the item it was on.
    #[inline]
    fn setting(mut self, set: impl FnOnce(&mut RecordViewSpec<M>)) -> RecordView<M, C::Settled> {
        set(&mut self.spec);
        RecordView::at(self.spec)
    }

    /// Where the page opens: a page of its own, or a dialog or drawer over the table, which
    /// stays where it was. Unsaid, a resource whose form edits in a dialog and that has no cards
    /// or related lists opens it in the same kind of dialog; else
    /// [`Panel::view_in`](crate::Panel::view_in) decides, a page of its own by default.
    #[must_use]
    pub fn open_in(self, place: Place) -> RecordView<M, C::Settled> {
        self.setting(|view| view.place = Some(place))
    }

    /// How the dialog or drawer a record opens in looks: its width, its heading in place of the
    /// record's title (`"Order :title"`), what it says under it. Its page shows them too, at the
    /// page's own width.
    ///
    /// ```ignore
    /// view.open_in(Place::Drawer).window(Window::new().width(Width::Wide))
    /// ```
    ///
    /// # Panics
    ///
    /// At start, when a text names a placeholder other than `:title`, `:label` and `:plural`.
    #[must_use]
    pub fn window(self, window: Window) -> RecordView<M, C::Settled> {
        self.setting(|view| view.window = Some(window))
    }

    /// How the page shows its values: [`ViewStyle::Details`], or the edit form disabled with
    /// [`ViewStyle::DisabledForm`] (for a resource with a form). The panel's
    /// [`view_style`](crate::Panel::view_style) otherwise.
    #[must_use]
    pub fn style(self, style: ViewStyle) -> RecordView<M, C::Settled> {
        self.setting(|view| view.style = Some(style))
    }
}

impl<M: Model, C> RecordView<M, C> {
    /// Names the value shown next: a column of the model, `.detail(Order::number)`, a relation
    /// the resource lists, a belongs-to, `.detail(Order::customer)`, a many-to-many in
    /// `sync(..)`, or a has-many in `rows(..)`. Naming any replaces the values the page takes from the form. The methods that
    /// follow change this value; a field of an input struct doesn't compile here.
    ///
    /// # Panics
    ///
    /// When the relation isn't listed, or is neither a belongs-to, a many-to-many in
    /// `sync(..)` nor a has-many in `rows(..)`, or the page names the value twice.
    #[must_use]
    #[track_caller]
    pub fn detail<X: DetailOf<M, K>, K>(self, value: X) -> RecordView<M, X::Cursor> {
        RecordView::at(self.spec.detail(value))
    }

    /// The value's label. Without it the label is the form's, or the column's name in words.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self
    where
        C: DetailCursor,
    {
        self.spec.last().label = Some(label.into());
        self
    }

    /// How many of its section's columns the value takes, `.span(Columns::Two)`; one by
    /// default. `.span(Span::Full)`, or [`wide`](Self::wide), takes them all, however many
    /// there are.
    #[must_use]
    pub fn span(mut self, span: impl Into<Span>) -> Self
    where
        C: DetailCursor,
    {
        let entry = self.spec.last();
        span.into().apply(&mut entry.span, &mut entry.wide);
        self
    }

    /// The value takes its section's whole width, however many columns there are.
    #[must_use]
    pub fn wide(mut self) -> Self
    where
        C: DetailCursor,
    {
        self.spec.last().wide = true;
        self
    }

    /// Starts a tab at the value named next; it runs to the next tab or the page's end. One
    /// tab shows at a time; values before the first tab show above them. A detail follows it:
    /// a tab with nothing in it doesn't compile.
    #[must_use]
    pub fn tab(mut self, label: impl Into<String>) -> RecordView<M, OnTab>
    where
        C: StartsTab,
    {
        self.spec.sections.start_tab(label.into());
        RecordView::at(self.spec)
    }

    /// Boxes the values from the one named next under `legend`; the box runs to the next
    /// fieldset, section or tab, or the page's end. A detail follows it.
    #[must_use]
    pub fn fieldset(mut self, legend: impl Into<String>) -> RecordView<M, OnFieldset>
    where
        C: StartsFieldset,
    {
        self.spec.sections.start_fieldset(legend.into());
        RecordView::at(self.spec)
    }

    /// Starts a section at the value named next; it runs to the next section or tab, or the
    /// page's end. A detail follows it: a section with no detail doesn't compile, at the page's
    /// end or before another section.
    #[must_use]
    pub fn section(mut self, heading: impl Into<String>) -> RecordView<M, OnSection>
    where
        C: StartsSection,
    {
        self.spec.sections.start(heading.into());
        RecordView::at(self.spec)
    }

    /// A line under the heading of the section just started.
    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self
    where
        C: SectionCursor,
    {
        self.spec.sections.describe(text.into());
        self
    }

    /// Lets the user fold the section just started by its heading; it starts open.
    #[must_use]
    pub fn collapsible(mut self) -> Self
    where
        C: SectionCursor,
    {
        self.spec.fold(false);
        self
    }

    /// Like [`collapsible`](Self::collapsible), and the section starts folded.
    #[must_use]
    pub fn collapsed(mut self) -> Self
    where
        C: SectionCursor,
    {
        self.spec.fold(true);
        self
    }

    /// Puts the heading and description of the section just started beside its values, on a
    /// wide window, rather than above them.
    #[must_use]
    pub fn aside(mut self) -> Self
    where
        C: SectionCursor,
    {
        self.spec.set_aside();
        self
    }

    /// How many columns the values are laid out in: the page's, before its first detail, the
    /// section's, right after [`section`](Self::section), or the fieldset's, right after
    /// [`fieldset`](Self::fieldset). The panel's
    /// [`form_columns`](crate::Panel::form_columns) otherwise. After a detail it doesn't
    /// compile: a detail takes [`span`](Self::span) or [`wide`](Self::wide).
    #[must_use]
    pub fn columns(mut self, columns: Columns) -> Self
    where
        C: TakesColumns,
    {
        self.spec.sections.columns(columns);
        self
    }

    /// Where labels sit: above their values by default, beside them, or hidden. Before the
    /// first detail it is the page's, for every value; right after a detail, that value's,
    /// which wins.
    ///
    /// ```ignore
    /// view.label_position(LabelPosition::Inline)
    ///     .detail(Order::number)
    ///     .detail(Order::notes).label_position(LabelPosition::Above)
    /// ```
    #[must_use]
    pub fn label_position(mut self, position: LabelPosition) -> Self
    where
        C: PageOrDetail,
    {
        self.spec.label_position(position);
        self
    }

    /// What the value shows when it is empty, translated as the panel's other texts are. A
    /// dash by default.
    #[must_use]
    pub fn placeholder(mut self, text: impl Into<String>) -> Self
    where
        C: DetailCursor,
    {
        self.spec.last().placeholder = Some(text.into());
        self
    }

    /// What an empty value does: [`Empty::Placeholder`] shows its placeholder, [`Empty::Hide`]
    /// leaves it out (and a section whose values are all empty). Before the first detail it is
    /// the page's; right after a detail, that value's. A value given its own
    /// [`placeholder`](Self::placeholder) shows it. The panel's
    /// [`view_empty`](crate::Panel::view_empty) otherwise, which shows them by default.
    ///
    /// ```ignore
    /// view.empty(Empty::Hide)
    ///     .detail(Product::name)
    ///     .detail(Product::description).empty(Empty::Placeholder)
    /// ```
    #[must_use]
    pub fn empty(mut self, empty: Empty) -> Self
    where
        C: PageOrDetail,
    {
        self.spec.empty(empty);
        self
    }

    /// A short note at the end of the value's label line, such as "Read only".
    #[must_use]
    pub fn hint(mut self, text: impl Into<String>) -> Self
    where
        C: DetailCursor,
    {
        self.spec.last().hint = Some(text.into());
        self
    }

    /// A line of help under the value.
    #[must_use]
    pub fn helper(mut self, text: impl Into<String>) -> Self
    where
        C: DetailCursor,
    {
        self.spec.last().helper = Some(text.into());
        self
    }

    /// Text before the value, such as "No.".
    #[must_use]
    pub fn prefix(mut self, text: impl Into<String>) -> Self
    where
        C: DetailCursor,
    {
        self.spec.last().prefix = Some(text.into());
        self
    }

    /// Text after the value, such as "kg".
    #[must_use]
    pub fn suffix(mut self, text: impl Into<String>) -> Self
    where
        C: DetailCursor,
    {
        self.spec.last().suffix = Some(text.into());
        self
    }

    /// Who gets the value, from the page's context, as everywhere in the panel; for anyone else the
    /// page doesn't have it. Who doesn't get the table's column of it
    /// ([`Table::allowed`](crate::Table::allowed)) doesn't get it here either. It is asked once a
    /// request; given again, both must agree.
    ///
    /// ```ignore
    /// view.detail(Order::margin_cents).allowed(|cx: &PageContext<User>| cx.user().is_admin)
    /// ```
    ///
    /// # Panics
    ///
    /// At start, when `U` isn't the panel's type of user.
    #[must_use]
    pub fn allowed<U: PanelUser>(mut self, allowed: impl Fn(&PageContext<U>) -> bool + Send + Sync + 'static) -> Self
    where
        C: DetailCursor,
    {
        self.spec.last().rules.add(allowed);
        self
    }

    /// The value's text in a colour of the panel's palette.
    #[must_use]
    pub fn color(mut self, color: Color) -> Self
    where
        C: DetailCursor,
    {
        self.spec.last().color = Some(color);
        self
    }

    /// Text shown when the pointer rests on the value, worked out from the record; `None`, or
    /// an empty text, shows none.
    #[must_use]
    pub fn tooltip<R: Into<Option<String>>>(mut self, text: impl Fn(&M) -> R + Send + Sync + 'static) -> Self
    where
        C: SingleValueCursor,
    {
        self.spec.look().tooltip = Some(row_text(text));
        self
    }

    /// Makes the value a link to the address worked out from the record; `None`, or an empty
    /// text, leaves the value without one.
    #[must_use]
    pub fn link<R: Into<Option<String>>>(mut self, address: impl Fn(&M) -> R + Send + Sync + 'static) -> Self
    where
        C: SingleValueCursor,
    {
        self.spec.look().url = Some(row_text(address));
        self
    }

    /// Opens the value's [link](Self::link) in a new tab.
    #[must_use]
    pub fn new_tab(mut self) -> Self
    where
        C: SingleValueCursor,
    {
        self.spec.look().new_tab = true;
        self
    }

    /// Adds a button that copies the value.
    #[must_use]
    pub fn copyable(mut self) -> Self
    where
        C: SingleValueCursor,
    {
        self.spec.look().copyable = true;
        self
    }

    /// An icon before the value.
    #[must_use]
    pub fn icon(mut self, icon: Icon) -> Self
    where
        C: SingleValueCursor,
    {
        self.spec.look().icon = Some(icon);
        self
    }

    /// Shows the value as `kind` says, as a table's column does: one of
    /// [`navis::kind`](crate::kind)'s, or a plugin's. On a value of a type the kind doesn't
    /// show, it doesn't compile. The options below are short for a built-in kind.
    #[must_use]
    pub fn kind<K>(mut self, kind: K) -> Self
    where
        C: SingleValueCursor,
        K: ColumnKind<C::Value>,
    {
        self.spec.look().kind = Some(Shows::new::<K, C::Value>(kind));
        self.spec.last().as_cell = true;
        self
    }

    /// Shows the value as money in `currency`, such as [`Currency::USD`].
    #[must_use]
    pub fn money(self, currency: Currency) -> Self
    where
        C: SingleValueCursor,
        C::Value: Numerical,
    {
        self.kind(MoneyKind::new(currency))
    }

    /// Money kept in the currency's smallest unit, such as cents: `1999` shows as `$19.99`.
    #[must_use]
    pub fn money_minor(self, currency: Currency) -> Self
    where
        C: SingleValueCursor,
        C::Value: WholeNumber,
    {
        self.kind(MinorMoneyKind::new(currency))
    }

    /// Shows a number with thousands separators and `decimals` digits after the decimal point.
    #[must_use]
    pub fn numeric(self, decimals: u8) -> Self
    where
        C: SingleValueCursor,
        C::Value: Numerical,
    {
        self.kind(NumberKind::new(decimals))
    }

    /// Shows only the date of a date or a moment.
    #[must_use]
    pub fn date(self) -> Self
    where
        C: SingleValueCursor,
        C::Value: Dated,
    {
        self.kind(DateKind)
    }

    /// Shows the date and the time.
    #[must_use]
    pub fn date_time(self) -> Self
    where
        C: SingleValueCursor,
        C::Value: Dated + Timed,
    {
        self.kind(DateTimeKind)
    }

    /// Shows only the time of day.
    #[must_use]
    pub fn time(self) -> Self
    where
        C: SingleValueCursor,
        C::Value: Timed,
    {
        self.kind(TimeKind)
    }

    /// Shows a time, or a date and time, to the second; to the minute by default.
    #[must_use]
    pub fn with_seconds(mut self) -> Self
    where
        C: SingleValueCursor,
        C::Value: Timed,
    {
        self.spec.look().seconds = true;
        self
    }

    /// Shows how long ago the moment was: "3 hours ago".
    #[must_use]
    pub fn since(self) -> Self
    where
        C: SingleValueCursor,
        C::Value: Dated,
    {
        self.kind(SinceKind)
    }

    /// Shows the value as a badge, coloured as the table's column of it says with
    /// `.color_for(..)`.
    #[must_use]
    pub fn badge(self) -> Self
    where
        C: SingleValueCursor,
    {
        self.kind(BadgeKind)
    }

    /// Shows the stored picture the value names, small and of one size, the record's title as its
    /// text for a screen reader. A column of several shows the first and "+N". Its file is on the
    /// disk the form's file field of that name keeps files on, else on `public`, unless
    /// [`disk`](Self::disk) says; an `http` or `https` address shows as it is. An empty value, or
    /// a file that is gone, shows a quiet tile in its place.
    ///
    /// ```ignore
    /// view.detail(Product::photo).image().round()
    /// ```
    #[must_use]
    pub fn image(self) -> RecordView<M, OnImage<C>>
    where
        C: SingleValueCursor,
        C::Value: FilePath,
    {
        RecordView::at(self.kind(ImageKind::new()).spec)
    }

    /// Shows the [picture](Self::image) in a circle, such as a person's.
    #[must_use]
    pub fn round(mut self) -> Self
    where
        C: ImageCursor,
    {
        self.spec.look().change_image(ImageKind::round);
        self
    }

    /// The disk the [picture](Self::image)'s file is on, as the application's `filesystems`
    /// names it.
    #[must_use]
    pub fn disk(mut self, name: impl Into<String>) -> Self
    where
        C: ImageCursor,
    {
        self.spec.look().change_image(|image| image.disk(name));
        self
    }

    /// Shows a colour written as `#rgb` or `#rrggbb` as a dot of it, with the value where the
    /// pointer rests and for a screen reader. Any other text shows as it is.
    #[must_use]
    pub fn swatch(self) -> Self
    where
        C: SingleValueCursor,
        C::Value: Textual,
    {
        self.kind(SwatchKind)
    }
}

/// One value on the page, as its template draws it.
#[derive(Debug, Serialize)]
pub(crate) struct EntryView {
    pub name: String,
    pub label: String,
    /// `full` for its section's whole width, else how many of its columns it takes.
    pub span: &'static str,
    /// `cell`: as the table shows it; else the form field's kind: `markdown`, `textarea`,
    /// `tags`, `choices`, `rows`, `pairs`, `file` or `files`.
    pub kind: &'static str,
    pub cell: Option<Cell>,
    pub field: Option<FieldView>,
    /// Markdown as safe HTML.
    pub html: Option<String>,
    /// Nothing to show: the template says so.
    pub empty: bool,
    /// `above`, `inline` or `hidden`.
    pub label_position: &'static str,
    /// What an empty value shows, when not a dash.
    pub placeholder: Option<String>,
    pub hint: Option<String>,
    pub helper: Option<String>,
    pub prefix: Option<String>,
    pub suffix: Option<String>,
    pub color: Option<&'static str>,
}

impl EntryView {
    /// The entry with what `spec` adds to its value, its texts in the reader's language;
    /// `labels` is where the page puts labels.
    pub(crate) fn dressed(mut self, spec: &EntrySpec, labels: LabelPosition, names: &Names<'_>) -> Self {
        let text = |text: &Option<String>| text.as_deref().map(|text| names.text(text));
        self.label_position = spec.label_position.unwrap_or(labels).as_str();
        self.placeholder = text(&spec.placeholder);
        self.hint = text(&spec.hint);
        self.helper = text(&spec.helper);
        self.prefix = text(&spec.prefix);
        self.suffix = text(&spec.suffix);
        self.color = spec.color.map(Color::as_str);
        if let (Some(cell), Some(placeholder)) = (&mut self.cell, &self.placeholder)
            && cell.placeholder
        {
            cell.text.clone_from(placeholder);
        }
        self
    }
}

/// A run of values under one heading; the values before the first section have none.
#[derive(Debug, Default, Serialize)]
pub(crate) struct EntrySection {
    /// The tab this run of values starts.
    pub tab: Option<crate::form::PartView>,
    pub heading: Option<String>,
    pub description: Option<String>,
    pub columns: Option<u8>,
    pub collapsible: bool,
    pub collapsed: bool,
    pub aside: bool,
    /// The fieldset's legend, when the run is a fieldset.
    pub legend: Option<String>,
    pub entries: Vec<EntryView>,
}

/// The form fields a record's page draws as their kind asks rather than as a table's cell.
pub(crate) const FIELD_KINDS: [&str; 8] = [
    "markdown", "textarea", "tags", "choices", "rows", "pairs", "file", "files",
];

/// An entry of the form field `field`: empty when it holds nothing.
pub(crate) fn field_entry(name: &'static str, label: String, span: &'static str, field: FieldView) -> EntryView {
    let empty = match field.control {
        "tags" | "choices" | "rows" => field.items.as_array().is_none_or(Vec::is_empty),
        "pairs" => field.items.as_object().is_none_or(serde_json::Map::is_empty),
        "file" => field.file.is_none(),
        "files" => field.files.is_empty(),
        _ => field.value.trim().is_empty(),
    };
    let html = (field.control == "markdown" && !empty).then(|| crate::markdown::to_html(&field.value));
    EntryView {
        name: name.to_owned(),
        label,
        span,
        kind: field.control,
        cell: None,
        field: Some(field),
        html,
        empty,
        label_position: LabelPosition::Above.as_str(),
        placeholder: None,
        hint: None,
        helper: None,
        prefix: None,
        suffix: None,
        color: None,
    }
}

/// An entry of a value as the table shows it.
pub(crate) fn cell_entry(label: String, span: &'static str, cell: Cell) -> EntryView {
    EntryView {
        name: cell.name.clone(),
        label,
        span,
        kind: "cell",
        empty: cell.empty,
        cell: Some(cell),
        field: None,
        html: None,
        label_position: LabelPosition::Above.as_str(),
        placeholder: None,
        hint: None,
        helper: None,
        prefix: None,
        suffix: None,
        color: None,
    }
}

/// The span a template reads: `full`, or `1` to `4`.
pub(crate) const fn span_of(span: Option<Columns>, wide: bool) -> &'static str {
    if wide {
        return "full";
    }
    match span {
        Some(Columns::Two) => "2",
        Some(Columns::Three) => "3",
        Some(Columns::Four) => "4",
        _ => "1",
    }
}

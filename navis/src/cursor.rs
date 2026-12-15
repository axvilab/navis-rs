//! The state of a definition's chain, as a type: the item the chain is on. An option exists
//! only after the item it describes, and a definition ends only on a finished item.
//!
//! What every container shares lives here: the traits [`Cursor`] and [`Complete`], the two
//! neutral states [`NoItem`] and [`AfterSetting`], `cursor!`, which makes a container's item
//! states, and a section's state [`OnSection`] with the traits about sections and columns, which
//! a form, a page's form and a record's page share. A container's own items and the traits that
//! gate its options live with the container ([`table::cursor`](crate::table::cursor),
//! [`form::cursor`](crate::form::cursor), [`record_view::cursor`](crate::record_view::cursor)).
//!
//! A cursor is a zero-sized marker kept in `PhantomData`: it costs nothing when a definition is
//! built and is gone before a request is served.

use std::marker::PhantomData;

/// Nothing named yet.
pub struct NoItem;

/// A setting of the whole container after its items: an item's option doesn't follow it.
pub struct AfterSetting;

/// Any state of a definition's chain. A plugin's own item implements it, with [`Complete`].
pub trait Cursor {
    /// The state after a setting of the whole container.
    type Settled: Cursor;
}

/// A state a definition may end on. Kept apart from [`Cursor`] so that a plugin's item that
/// isn't finished yet, such as a heading still waiting for its first entry, can be a state
/// without being an end.
#[diagnostic::on_unimplemented(
    message = "a definition can't end on `{Self}`, an item that isn't finished",
    label = "the definition ends on an unfinished item",
    note = "a section, a tab, a step or a fieldset needs a field or a detail after it: `.section(\"Price\").field(Product::price_cents)`; leave out one with nothing in it"
)]
pub trait Complete: Cursor {}

/// A column or a detail, the state `C`, that [`.image()`](crate::Table::image) shows as a picture:
/// what followed it before still does, and the picture's own options with it.
pub struct OnImage<C>(PhantomData<fn() -> C>);

/// A state whose last item is shown as a picture: the picture's options follow it.
#[diagnostic::on_unimplemented(
    message = "`.round()` and `.disk(..)` follow `.image()`, but here they follow `{Self}`",
    label = "needs `.image()` before it",
    note = "they say how a picture shows and where its file is: `.column(Product::photo).image().round()`"
)]
pub trait ImageCursor: Cursor {}

/// A table's state whose last item is a column or a filter: who gets it follows it. It isn't
/// exported: it only bounds [`Table::allowed`](crate::Table::allowed).
#[diagnostic::on_unimplemented(
    message = "`.allowed(..)` follows the column or the filter it is about, but here it follows `{Self}`",
    label = "needs a column or a filter right before it",
    note = "name the item first: `.column(Order::margin_cents).allowed(..)`, `.filter(Order::margin_cents).allowed(..)`; who sees the whole table is the resource's `allowed` or its policy"
)]
pub trait TakesAllowed: Cursor {
    /// Whether the item is a filter.
    const FILTER: bool;
}

/// Makes each state a [`Cursor`], settling into the state after `=>`, and a [`Complete`] one:
/// `cursor! { OnColumn<T>, T => AfterSetting; }`.
macro_rules! cursor {
    ($($state:ty $(, $param:ident)* => $settled:ty;)*) => {
        $(
            #[diagnostic::do_not_recommend]
            impl<$($param),*> $crate::cursor::Cursor for $state {
                type Settled = $settled;
            }
            #[diagnostic::do_not_recommend]
            impl<$($param),*> $crate::cursor::Complete for $state {}
        )*
    };
}
pub(crate) use cursor;

cursor! {
    NoItem => NoItem;
    AfterSetting => AfterSetting;
    OnImage<C>, C => AfterSetting;
}

#[diagnostic::do_not_recommend]
impl<C> ImageCursor for OnImage<C> {}

/// A section just started, waiting for its first field or detail: `.section("Visibility")`.
pub struct OnSection;

/// A section just started: its own options follow it.
#[diagnostic::on_unimplemented(
    message = "a section's option follows `.section(..)`, but here it follows `{Self}`",
    label = "needs `.section(..)` right before it",
    note = "a section folds or sits aside with `.collapsible()`, `.collapsed()` and `.aside()` right after it: `.section(\"Payment\").collapsible()`; a field or a detail takes `.helper(..)`"
)]
pub trait SectionCursor: Cursor {}

/// A state where columns may be set: the container's, before its first field or detail, or a
/// section's, right after it starts.
#[diagnostic::on_unimplemented(
    message = "`.columns(..)` sets the columns of the form or the page before its first field or detail, or a section's or a fieldset's right after it starts, but here it follows `{Self}`",
    label = "a field, a detail or a setting comes before it",
    note = "move it before the first field or detail, or right after the section's `.section(..)`; a field or a detail takes several columns with `.span(..)`, or the whole row with `.wide()`"
)]
pub trait TakesColumns: Cursor {}

/// A state a section may start after: not a section still waiting for its first field or
/// detail.
#[diagnostic::on_unimplemented(
    message = "a section starts with a field or a detail, but `.section(..)` follows `{Self}`",
    label = "a section with nothing in it before it",
    note = "name the earlier section's fields or details before the next `.section(..)`, or leave the empty one out"
)]
pub trait NotSection: Cursor {}

// A section isn't finished until a field or a detail follows it, so it isn't `Complete`, and a
// setting or a block after it leaves the chain waiting for one.
#[diagnostic::do_not_recommend]
impl Cursor for OnSection {
    type Settled = OnSection;
}

#[diagnostic::do_not_recommend]
impl SectionCursor for OnSection {}

#[diagnostic::do_not_recommend]
impl TakesColumns for NoItem {}
#[diagnostic::do_not_recommend]
impl TakesColumns for OnSection {}

#[diagnostic::do_not_recommend]
impl NotSection for NoItem {}
#[diagnostic::do_not_recommend]
impl NotSection for AfterSetting {}

/// A step just started, waiting for its first field: `.step("Address")`.
pub struct OnStep;

/// A tab just started, waiting for its first field or detail: `.tab("Pricing")`.
pub struct OnTab;

/// A fieldset just started, waiting for its first field or detail: `.fieldset("Discount")`.
pub struct OnFieldset;

// None of them is finished until a field or a detail follows, as a section isn't.
#[diagnostic::do_not_recommend]
impl Cursor for OnStep {
    type Settled = OnStep;
}
#[diagnostic::do_not_recommend]
impl Cursor for OnTab {
    type Settled = OnTab;
}
#[diagnostic::do_not_recommend]
impl Cursor for OnFieldset {
    type Settled = OnFieldset;
}

/// A state a step may start after: nothing waiting.
#[diagnostic::on_unimplemented(
    message = "a step starts with a field, but `.step(..)` follows `{Self}`",
    label = "a step, a tab, a section or a fieldset with nothing in it before it",
    note = "name the earlier part's fields before the next `.step(..)`, or leave the empty one out"
)]
pub trait StartsStep: Cursor {}

/// A state a tab may start after: nothing waiting, or a step just started, whose first part
/// the tab is.
#[diagnostic::on_unimplemented(
    message = "a tab starts with a field or a detail, but `.tab(..)` follows `{Self}`",
    label = "a tab, a section or a fieldset with nothing in it before it",
    note = "name the earlier part's fields before the next `.tab(..)`, or leave the empty one out; a tab may start right after `.step(..)`"
)]
pub trait StartsTab: Cursor {}

/// A state a section may start after: nothing waiting, or a tab or a step just started, whose
/// first section it is.
#[diagnostic::on_unimplemented(
    message = "a section starts with a field or a detail, but `.section(..)` follows `{Self}`",
    label = "a section or a fieldset with nothing in it before it",
    note = "name the earlier section's fields or details before the next `.section(..)`, or leave the empty one out"
)]
pub trait StartsSection: Cursor {}

/// A state a fieldset may start after: nothing waiting, or a step, a tab or a section just
/// started, whose first fieldset it is.
#[diagnostic::on_unimplemented(
    message = "a fieldset starts with a field or a detail, but `.fieldset(..)` follows `{Self}`",
    label = "a fieldset with nothing in it before it",
    note = "name the earlier fieldset's fields or details before the next `.fieldset(..)`, or leave the empty one out"
)]
pub trait StartsFieldset: Cursor {}

/// A tab or a step just started: its icon follows it.
#[diagnostic::on_unimplemented(
    message = "an icon follows `.tab(..)` or `.step(..)`, but here it follows `{Self}`",
    label = "needs `.tab(..)` or `.step(..)` right before it",
    note = "name the tab or the step first: `.tab(\"Pricing\").icon(Icon::Tag)`"
)]
pub trait TabCursor: Cursor {}

/// A section or a step just started: the line under its heading follows it.
#[diagnostic::on_unimplemented(
    message = "a description follows `.section(..)` or `.step(..)`, but here it follows `{Self}`",
    label = "needs `.section(..)` or `.step(..)` right before it",
    note = "`.description(..)` is the line under a section's heading or a step's name: `.section(\"Payment\").description(\"Tax included.\")`; a field or a detail takes `.helper(..)`"
)]
pub trait TakesDescription: Cursor {}

#[diagnostic::do_not_recommend]
impl<C: NotSection> StartsStep for C {}

#[diagnostic::do_not_recommend]
impl<C: NotSection> StartsTab for C {}
#[diagnostic::do_not_recommend]
impl StartsTab for OnStep {}

#[diagnostic::do_not_recommend]
impl<C: StartsTab> StartsSection for C {}
#[diagnostic::do_not_recommend]
impl StartsSection for OnTab {}

#[diagnostic::do_not_recommend]
impl<C: StartsSection> StartsFieldset for C {}
#[diagnostic::do_not_recommend]
impl StartsFieldset for OnSection {}

#[diagnostic::do_not_recommend]
impl TabCursor for OnTab {}
#[diagnostic::do_not_recommend]
impl TabCursor for OnStep {}

#[diagnostic::do_not_recommend]
impl TakesDescription for OnSection {}
#[diagnostic::do_not_recommend]
impl TakesDescription for OnStep {}

#[diagnostic::do_not_recommend]
impl TakesColumns for OnFieldset {}

//! The item a record page's chain is on, as a type: a detail's option exists only after a
//! detail, an option that dresses one value only after a detail of one value, and a section's
//! only right after the section.
//!
//! ```ignore
//! view                                     // RecordView<Order, NoItem>
//!     .label_position(LabelPosition::Inline) // the page's, before its first detail
//!     .detail(Order::number)               // RecordView<Order, OnDetail<String>>
//!     .copyable()                          // a detail of one value only
//!     .detail(Order::tags)                 // RecordView<Order, OnManyToManyDetail<Tag>>
//!     .section("Payment")                  // RecordView<Order, OnSection>
//!     .aside()                             // the section's, right after it
//!     .detail(Order::total_cents)          // the section's first detail
//! ```
//!
//! The states every container shares, [`NoItem`] and [`AfterSetting`], a section's
//! [`OnSection`], and the traits [`Cursor`], [`Complete`] and those about sections and columns
//! are the panel's own, as a form has them; the items and the traits here are the record page's.
//! A cursor is a zero-sized marker kept in `PhantomData`: it costs nothing when the page is
//! defined and is gone before a request is served. An application never names one: a resource's
//! `fn view` returns `RecordView<Order>` and `#[navis::resource]` adds `impl Complete`, and a
//! helper writes `fn payment<C: Cursor>(v: RecordView<Order, C>) -> RecordView<Order, impl Complete>`.

use std::marker::PhantomData;

use crate::cursor::cursor;
pub use crate::cursor::{
    AfterSetting, Complete, Cursor, ImageCursor, NoItem, NotSection, OnFieldset, OnImage, OnSection, OnTab,
    SectionCursor, StartsFieldset, StartsSection, StartsTab, TakesColumns,
};

/// A detail showing a value of `T`: a column of the model, `Order::number`, or the record a
/// belongs-to leads to, `Order::customer`.
pub struct OnDetail<T>(PhantomData<fn() -> T>);

/// The detail of a many-to-many in `sync(..)`, which shows records of `N` as chips:
/// `.detail(Order::tags)`.
pub struct OnManyToManyDetail<N>(PhantomData<fn() -> N>);

/// A state whose last item is a detail: the detail's options follow it.
#[diagnostic::on_unimplemented(
    message = "a detail's option follows its detail, but here it follows `{Self}`",
    label = "needs a detail right before it",
    note = "name the detail first, `.detail(Order::number).label(..)`; after `.section(..)` or a page's setting there is no detail to change"
)]
pub trait DetailCursor: Cursor {
    /// The type of the detail's value.
    type Value;
}

/// A detail of one value: what dresses that value, and the kind it shows as, follow it.
#[diagnostic::on_unimplemented(
    message = "`.link(..)`, `.tooltip(..)`, `.copyable()`, `.icon(..)`, `.new_tab()` and a kind such as `.money(..)` follow a detail of one value, but here they follow `{Self}`",
    label = "needs a column's or a belongs-to's detail right before it",
    note = "a many-to-many's detail shows its records as chips, each leading to its own page, so there is no one value to link, explain, copy, mark or show as a kind; name a detail of one value first: `.detail(Order::number).copyable()`"
)]
pub trait SingleValueCursor: DetailCursor {}

/// A state where `.label_position(..)` and `.empty(..)` may be set: the page's, before its first
/// detail, or a detail's, right after it.
#[diagnostic::on_unimplemented(
    message = "`.label_position(..)` and `.empty(..)` set the page's before its first detail, or a detail's right after it, but here they follow `{Self}`",
    label = "needs the page's start or a detail right before it",
    note = "before the first `.detail(..)` they set every value's, `view.empty(Empty::Hide)`; right after a detail, that value's, `.detail(Order::placed_at).empty(Empty::Placeholder)`; a section takes neither"
)]
pub trait PageOrDetail: Cursor {}

cursor! {
    OnDetail<T>, T => AfterSetting;
    OnManyToManyDetail<N>, N => AfterSetting;
}

#[diagnostic::do_not_recommend]
impl<T> DetailCursor for OnDetail<T> {
    type Value = T;
}
#[diagnostic::do_not_recommend]
impl<N> DetailCursor for OnManyToManyDetail<N> {
    type Value = Vec<N>;
}

// A many-to-many's chips each link to their record and show no tooltip, copy button or icon of
// the whole, so only a detail of one value takes them.
#[diagnostic::do_not_recommend]
impl<T> SingleValueCursor for OnDetail<T> {}

// A detail shown as a picture is the detail it was.
#[diagnostic::do_not_recommend]
impl<C: DetailCursor> DetailCursor for OnImage<C> {
    type Value = C::Value;
}
#[diagnostic::do_not_recommend]
impl<C: SingleValueCursor> SingleValueCursor for OnImage<C> {}
#[diagnostic::do_not_recommend]
impl<C: PageOrDetail> PageOrDetail for OnImage<C> {}
#[diagnostic::do_not_recommend]
impl<C: NotSection> NotSection for OnImage<C> {}

#[diagnostic::do_not_recommend]
impl PageOrDetail for NoItem {}
#[diagnostic::do_not_recommend]
impl<T> PageOrDetail for OnDetail<T> {}
#[diagnostic::do_not_recommend]
impl<N> PageOrDetail for OnManyToManyDetail<N> {}

#[diagnostic::do_not_recommend]
impl<T> NotSection for OnDetail<T> {}
#[diagnostic::do_not_recommend]
impl<N> NotSection for OnManyToManyDetail<N> {}

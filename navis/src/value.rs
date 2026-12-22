//! What a value is, as a trait: an option that only makes sense for one kind of value, such as
//! money for numbers or a pause for a box the user types in, asks for the trait, so on a column
//! or field of another type it doesn't compile.
//!
//! Each trait is implemented for the framework's own types and an `Option` of one. A newtype of
//! the application opts in with one line:
//!
//! ```
//! # struct Cents(i64);
//! impl navis::WholeNumber for Cents {}
//! ```
//!
//! The traits are markers: they have no methods, cost nothing at run time, and only change what
//! compiles.

use laravel::db::{Decode, Json, JsonElement};
use laravel::http::UploadedFile;
use laravel::numeric::Decimal;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::{Timestamp, ZonedDateTime};
use laravel::validation::Sometimes;

/// A number: whole numbers, `f32`, `f64` and `Decimal`, or an `Option` of one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a number",
    label = "needs a column or field of numbers",
    note = "numbers are `i8` to `u64`, `f32`, `f64` and `Decimal`, or an `Option` of one; a newtype over one says so with `impl navis::Numerical for Price {{}}`"
)]
pub trait Numerical {}

/// A whole number, such as money kept in a currency's smallest unit (cents).
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a whole number",
    label = "needs a column or field of whole numbers",
    note = "whole numbers are `i8` to `u64`, or an `Option` of one; a newtype over one says so with `impl navis::WholeNumber for Cents {{}}`; money kept as a decimal or text takes `.money(..)`"
)]
pub trait WholeNumber {}

/// A date, or a moment that has one: `Timestamp`, `Date`, `DateTime`, `ZonedDateTime`, or an
/// `Option` of one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a date",
    label = "needs a column or field of dates",
    note = "dates are `Timestamp`, `ZonedDateTime`, `civil::Date` and `civil::DateTime` from `laravel::time`, or an `Option` of one; a newtype over one says so with `impl navis::Dated for Birthday {{}}`"
)]
pub trait Dated {}

/// A time of day, or a moment that has one: `Timestamp`, `DateTime`, `ZonedDateTime`, `Time`,
/// or an `Option` of one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no time of day",
    label = "needs a column or field with a time of day",
    note = "times are `Timestamp`, `ZonedDateTime`, `civil::DateTime` and `civil::Time` from `laravel::time`, or an `Option` of one; a `civil::Date` has no time; a newtype over one says so with `impl navis::Timed for OpensAt {{}}`"
)]
pub trait Timed {}

/// Text: `String`, or an `Option` of one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't text",
    label = "needs a column or field of text",
    note = "text is a `String`, or an `Option` of one; a newtype over one says so with `impl navis::Textual for Slug {{}}`"
)]
pub trait Textual {}

/// Where stored files are: a path as text, or a list of them in a `Json<Vec<String>>` column, or
/// an `Option` of either. What `.image()` shows as a picture.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't the path of a stored file",
    label = "needs a column that holds where a file is",
    note = "a file's path is a `String`, several are a `Json<Vec<String>>`, or an `Option` of either; a newtype over text says so with `impl navis::FilePath for Photo {{}}`"
)]
pub trait FilePath {}

/// An amount of money a form's field edits: a number, or text a decimal is read from. Every
/// [`Numerical`] type is one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't hold an amount of money",
    label = "needs a field of numbers or text",
    note = "money is a number (`i8` to `u64`, `f32`, `f64`, `Decimal`) or text a decimal is read from (`String`), or an `Option` of one; a newtype over text says so with `impl navis::Monetary for Amount {{}}`"
)]
pub trait Monetary {}

/// A value a filter asks a range of, for `.default_range(..)`: a number, or a date or a moment,
/// whose range is of days; or an `Option` of one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't filtered by a range",
    label = "needs a filter of numbers or dates",
    note = "a range filters numbers (`i8` to `u64`, `f32`, `f64`, `Decimal`) and dates (`Timestamp`, `ZonedDateTime`, `civil::Date`, `civil::DateTime`), or an `Option` of one; a filter of choices, of yes and no or of text takes `.default_value(..)`; a newtype over a number says so with `impl navis::Ranged for Cents {{ type End = i64; }}`"
)]
pub trait Ranged {
    /// What the range's ends are: the number itself, or a `civil::Date`.
    type End: std::fmt::Display + 'static;
}

/// A value `.footer_range()` shows the smallest and the largest of: a [`Numerical`] or a [`Dated`]
/// one. `K` tells which, and the compiler finds it.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no smallest and largest value to show",
    label = "needs a column of numbers or dates",
    note = "`.footer_range()` follows a column of numbers (`i8` to `u64`, `f32`, `f64`, `Decimal`) or dates (`Timestamp`, `ZonedDateTime`, `civil::Date`, `civil::DateTime`), or of an `Option` of one; `.footer_count()` follows any column"
)]
pub trait Spans<K> {
    const DATES: bool;
}

/// Tells [`Spans`] a number.
#[doc(hidden)]
pub struct OfNumbers;

/// Tells [`Spans`] a date.
#[doc(hidden)]
pub struct OfDates;

impl<T: Numerical> Spans<OfNumbers> for T {
    const DATES: bool = false;
}
impl<T: Dated> Spans<OfDates> for T {
    const DATES: bool = true;
}

/// What `.default_range(..)` starts a filter with: a range whose ends are both in it, as the
/// filter's two boxes say them, or one open at an end.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a range of `{E}` a filter can start with",
    label = "not a range of the filter's values with its ends in it",
    note = "a filter's range holds both its ends, so write `from..=to`, `from..` or `..=to`; a filter of dates or moments takes `civil::Date`s, as `today` is: `|today| today.saturating_sub(30.days())..=today`"
)]
pub trait FilterRange<E> {
    /// The first value in the range and the last.
    fn ends(self) -> (Option<E>, Option<E>);
}

impl<E> FilterRange<E> for std::ops::RangeInclusive<E> {
    fn ends(self) -> (Option<E>, Option<E>) {
        let (from, to) = self.into_inner();
        (Some(from), Some(to))
    }
}

impl<E> FilterRange<E> for std::ops::RangeFrom<E> {
    fn ends(self) -> (Option<E>, Option<E>) {
        (Some(self.start), None)
    }
}

impl<E> FilterRange<E> for std::ops::RangeToInclusive<E> {
    fn ends(self) -> (Option<E>, Option<E>) {
        (None, Some(self.end))
    }
}

/// A column whose filter `.default_value(..)` starts. Every type has it, and one filtered by a
/// range has it twice, so there the compiler can't choose: such a filter takes
/// `.default_range(..)`.
#[doc(hidden)]
pub trait StartsWithValue<K> {}

/// Tells [`StartsWithValue`] a filter of choices, of yes and no or of text.
#[doc(hidden)]
pub struct OneValue;

/// Tells [`StartsWithValue`] a filter of a range.
#[doc(hidden)]
pub struct ARangeTakesDefaultRange;

impl<T> StartsWithValue<OneValue> for T {}
impl<T: Ranged> StartsWithValue<ARangeTakesDefaultRange> for T {}

/// A file the user sends: `UploadedFile`, `Vec<UploadedFile>`, or an `Option` of one. Only the
/// framework's own type is stored, so no other type can be one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't an uploaded file",
    label = "needs a field of uploaded files",
    note = "a file field is the input struct's own `UploadedFile`, `Option<UploadedFile>` or `Vec<UploadedFile>`, named through the input: `.field(StoreProduct::photo)`"
)]
pub trait Uploaded: sealed::Stored {}

/// A column or field whose values are `V`: `V` itself, or `Option<V>` for a nullable one. A
/// value given for one of its values, such as a badge's colour for a status, has its type; a
/// text's value may be given as a `&str`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't hold a value of `{V}`",
    label = "a value of another type",
    note = "give a value of the column's own type, or of the type inside its `Option`: `.color_for(Status::Active, Color::Success)` on a column of `Status` or `Option<Status>`"
)]
pub trait Holds<V>: sealed::OwnValue<V> {}

/// One value that a form may offer as a choice of several, for `.radio()` and `.buttons()`: an
/// enum that derives `laravel::Enum`, a value a field kind offers with fixed choices
/// ([`Control::select`](crate::kind::Control::select)), such as a whole number or text, or an
/// `Option` of one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't one value of several choices",
    label = "needs a field that holds one choice",
    note = "`.radio()` and `.buttons()` pick one value of an enum that derives `laravel::Enum`, or an `Option` of one; a list of them, `Vec<Finish>`, takes `.checkboxes()`"
)]
pub trait Choosable {}

/// A list of values ticked in boxes, for `.checkboxes()`: a `Vec` of an enum that derives
/// `laravel::Enum`, the `Json` column that keeps one, a `Sometimes` or an `Option` of one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a list of choices",
    label = "needs a field that holds several choices",
    note = "`.checkboxes()` ticks the values of a `Vec` of an enum that derives `laravel::Enum`, of the `Json` column that keeps one, or of an `Option` of either; a field of one choice takes `.radio()` or `.buttons()`"
)]
pub trait Tickable {}

/// A list of words, for `.split_keys(..)`: a `Vec` of text, the `Json` column that keeps one, a
/// `Sometimes` or an `Option` of one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a list of words",
    label = "needs a field that holds a list of text",
    note = "`.split_keys(..)` says what adds a word to a `Vec<String>`, to the `Json` column that keeps one, or to an `Option` of either"
)]
pub trait Worded {}

/// Implements a marker trait for each type, and for an `Option` of each type that has it.
macro_rules! marks {
    ($trait:ident: $($type:ty),* $(,)?) => {
        $(
            #[diagnostic::do_not_recommend]
            impl $trait for $type {}
        )*
        #[diagnostic::do_not_recommend]
        impl<T: $trait> $trait for Option<T> {}
    };
}

marks!(Numerical: i8, i16, i32, i64, u8, u16, u32, u64, usize, f32, f64, Decimal);
marks!(WholeNumber: i8, i16, i32, i64, u8, u16, u32, u64);
marks!(Dated: Timestamp, ZonedDateTime, Date, DateTime);
/// Implements [`Ranged`] for each type, whose ranges have ends of the type after it.
macro_rules! ranged {
    ($($type:ty => $end:ty),* $(,)?) => {
        $(
            #[diagnostic::do_not_recommend]
            impl Ranged for $type {
                type End = $end;
            }
        )*
        #[diagnostic::do_not_recommend]
        impl<T: Ranged> Ranged for Option<T> {
            type End = T::End;
        }
    };
}

ranged!(
    i8 => i8, i16 => i16, i32 => i32, i64 => i64, u8 => u8, u16 => u16, u32 => u32, u64 => u64, usize => usize,
    f32 => f32, f64 => f64, Decimal => Decimal,
    Timestamp => Date, ZonedDateTime => Date, Date => Date, DateTime => Date,
);

marks!(Timed: Timestamp, ZonedDateTime, DateTime, Time);
marks!(Textual: String);
marks!(FilePath: String, Json<Vec<String>>);

#[diagnostic::do_not_recommend]
impl<T: Numerical> Monetary for T {}
#[diagnostic::do_not_recommend]
impl Monetary for String {}
#[diagnostic::do_not_recommend]
impl Monetary for Option<String> {}

#[diagnostic::do_not_recommend]
impl Uploaded for UploadedFile {}
#[diagnostic::do_not_recommend]
impl Uploaded for Vec<UploadedFile> {}
#[diagnostic::do_not_recommend]
impl<T: Uploaded> Uploaded for Option<T> {}

impl<V> Holds<V> for V {}
#[diagnostic::do_not_recommend]
impl<V> Holds<V> for Option<V> {}
#[diagnostic::do_not_recommend]
impl Holds<&str> for String {}
#[diagnostic::do_not_recommend]
impl Holds<&str> for Option<String> {}

#[diagnostic::do_not_recommend]
impl<T: JsonElement + Decode> Choosable for T {}

#[diagnostic::do_not_recommend]
impl<T: Textual> Worded for Vec<T> {}
#[diagnostic::do_not_recommend]
impl<T: Worded> Worded for Json<T> {}
#[diagnostic::do_not_recommend]
impl<T: Worded> Worded for Sometimes<T> {}
#[diagnostic::do_not_recommend]
impl<T: Worded> Worded for Option<T> {}

#[diagnostic::do_not_recommend]
impl<T: Choosable> Tickable for Vec<T> {}
#[diagnostic::do_not_recommend]
impl<T: Tickable> Tickable for Json<T> {}
#[diagnostic::do_not_recommend]
impl<T: Tickable> Tickable for Sometimes<T> {}
#[diagnostic::do_not_recommend]
impl<T: Tickable> Tickable for Option<T> {}

/// The supertraits that keep [`Uploaded`] and [`Holds`] to Navis's own impls.
mod sealed {
    use super::UploadedFile;

    #[diagnostic::on_unimplemented(
        message = "`{Self}` can't be an uploaded file",
        label = "not the framework's `UploadedFile`",
        note = "only the framework's `UploadedFile` is stored, so only it, `Vec<UploadedFile>` and an `Option` of one are uploads"
    )]
    pub trait Stored {}
    #[diagnostic::do_not_recommend]
    impl Stored for UploadedFile {}
    #[diagnostic::do_not_recommend]
    impl Stored for Vec<UploadedFile> {}
    #[diagnostic::do_not_recommend]
    impl<T: Stored> Stored for Option<T> {}

    #[diagnostic::on_unimplemented(
        message = "`{Self}` holds only its own values, or those inside its `Option`",
        label = "a type of the application can't hold another"
    )]
    pub trait OwnValue<V> {}
    impl<V> OwnValue<V> for V {}
    impl<V> OwnValue<V> for Option<V> {}
    impl OwnValue<&str> for String {}
    impl OwnValue<&str> for Option<String> {}
}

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

use laravel::http::UploadedFile;
use laravel::numeric::Decimal;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::{Timestamp, ZonedDateTime};

use crate::form::cursor::Unchecked;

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

/// An amount of money a form's field edits: a number, or text a decimal is read from. Every
/// [`Numerical`] type is one.
#[diagnostic::on_unimplemented(
    message = "`{Self}` can't hold an amount of money",
    label = "needs a field of numbers or text",
    note = "money is a number (`i8` to `u64`, `f32`, `f64`, `Decimal`) or text a decimal is read from (`String`), or an `Option` of one; a newtype over text says so with `impl navis::Monetary for Amount {{}}`"
)]
pub trait Monetary {}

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

marks!(Numerical: i8, i16, i32, i64, u8, u16, u32, u64, f32, f64, Decimal);
marks!(WholeNumber: i8, i16, i32, i64, u8, u16, u32, u64);
marks!(Dated: Timestamp, ZonedDateTime, Date, DateTime);
marks!(Timed: Timestamp, ZonedDateTime, DateTime, Time);
marks!(Textual: String);

#[diagnostic::do_not_recommend]
impl<T: Numerical> Monetary for T {}
#[diagnostic::do_not_recommend]
impl Monetary for String {}
#[diagnostic::do_not_recommend]
impl Monetary for Option<String> {}

// A field named by its text has a type the form doesn't know: each option about a kind of value
// but files compiles after it, and the form checks the input struct's field at start. A file
// field is named through the input struct, so it needs no such check.
#[diagnostic::do_not_recommend]
impl Numerical for Unchecked {}
#[diagnostic::do_not_recommend]
impl WholeNumber for Unchecked {}
#[diagnostic::do_not_recommend]
impl Textual for Unchecked {}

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

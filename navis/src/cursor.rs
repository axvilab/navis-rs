//! The state of a definition's chain, as a type: the item the chain is on. An option exists
//! only after the item it describes, and a definition ends only on a finished item.
//!
//! What every container shares lives here: the traits [`Cursor`] and [`Complete`], the two
//! neutral states [`NoItem`] and [`AfterSetting`], and `cursor!`, which makes a container's
//! item states. A container's own items and the traits that gate its options live with the
//! container ([`table::cursor`](crate::table::cursor)).
//!
//! A cursor is a zero-sized marker kept in `PhantomData`: it costs nothing when a definition is
//! built and is gone before a request is served.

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
    message = "a table can't end on `{Self}`",
    label = "the definition ends on an unfinished item"
)]
pub trait Complete: Cursor {}

/// Makes each state a [`Cursor`], settling into the state after `=>`, and a [`Complete`] one:
/// `cursor! { OnColumn<T>, T => AfterSetting; }`.
macro_rules! cursor {
    ($($state:ty $(, $param:ident)* => $settled:ty;)*) => {
        $(
            impl<$($param),*> $crate::cursor::Cursor for $state {
                type Settled = $settled;
            }
            impl<$($param),*> $crate::cursor::Complete for $state {}
        )*
    };
}
pub(crate) use cursor;

cursor! {
    NoItem => NoItem;
    AfterSetting => AfterSetting;
}

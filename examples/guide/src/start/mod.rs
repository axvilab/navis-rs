//! The code of `docs/start/`.

mod app;
mod enter;
#[cfg(test)]
mod generated;
mod overview;
mod supplier;

pub use app::{configure, in_green};
pub use overview::{VoyagePolicy, fleet};
pub use supplier::{StoreSupplier, Supplier, Suppliers};

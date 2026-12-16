//! The code of `docs/start/`.

#[cfg(test)]
mod generated;
mod overview;
mod supplier;

pub use overview::{VoyagePolicy, fleet};
pub use supplier::{StoreSupplier, Supplier, Suppliers};

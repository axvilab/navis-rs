//! The panel the browser tests run against: a small resource for each part of Navis that lives in
//! the browser. A new part gets its resource here and its test in `e2e/tests`.

pub mod app;
pub mod cargo;
pub mod fields;
pub mod rows;
pub mod seeders;
pub mod today;
pub mod trips;
pub mod user;
pub mod work;

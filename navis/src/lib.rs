//! Navis: an admin panel for [Laravel Rust](https://crates.io/crates/laravel-rust).
//!
//! Add the panel in `src/app.rs` and say who may enter it:
//!
//! ```ignore
//! providers.add(navis::Panel::<User>::new().brand("Harbor Supplies"));
//!
//! impl navis::PanelUser for User {
//!     fn name(&self) -> String { self.name.clone() }
//!     fn email(&self) -> String { self.email.clone() }
//!     fn can_access_panel(&self) -> bool { self.is_admin }
//! }
//! ```

mod html;
mod i18n;
pub mod icon;
mod panel;
mod routes;
mod shell;
mod user;

pub use crate::icon::{Icon, IconPosition, IconSize};
pub use crate::panel::{Density, Panel};
pub use crate::user::PanelUser;

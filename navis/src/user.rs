//! Who may enter the panel.

use laravel::auth::Authenticatable;

/// The application's user, as the panel sees them. Implement it for the model the session guard
/// signs in.
pub trait PanelUser: Authenticatable + Send + Sync + 'static {
    /// The name the panel shows.
    fn name(&self) -> String;

    /// The email the panel shows under the name.
    fn email(&self) -> String;

    /// Whether this user may enter the panel. There is no default: the panel is closed to
    /// everyone until the application says who may come in.
    fn can_access_panel(&self) -> bool;

    /// The address of the user's picture. Without one the panel shows their initials.
    fn avatar_url(&self) -> Option<String> {
        None
    }
}

//! Who may enter the panel.

use laravel::auth::Authenticatable;

use crate::resource::short_name;

/// The application's user, as the panel sees them. Implement it for the model the session guard
/// signs in.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't the panel's type of user",
    label = "not a `navis::PanelUser`",
    note = "a context and an `allowed` name the panel's type of user, the model its session guard signs in, which implements `navis::PanelUser`"
)]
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

/// A type of user a handler or an `allowed` is written for, which the panel checks at start
/// against its own: [`Panel`](crate::Panel) names its type, a resource never does, so only the
/// start can compare the two.
#[doc(hidden)]
#[derive(Clone, Copy, Debug)]
pub struct UserType {
    id: std::any::TypeId,
    name: &'static str,
}

impl UserType {
    /// The type `U`.
    pub fn of<U: 'static>() -> Self {
        Self {
            id: std::any::TypeId::of::<U>(),
            name: std::any::type_name::<U>(),
        }
    }

    /// Stops the application at start when this isn't the panel's type of user, `panel`; `what`
    /// names the handler, such as "the action “Refund” of `orders`".
    ///
    /// # Panics
    ///
    /// When the two types differ.
    pub(crate) fn check(self, panel: Self, what: &str) {
        let (theirs, ours) = (short_name(self.name), short_name(panel.name));
        assert!(
            self.id == panel.id,
            "Navis: {what} is written for users of type `{theirs}`, but the panel's users are `{ours}`; write it for `{ours}`"
        );
    }
}

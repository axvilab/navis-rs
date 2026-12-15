//! The panel's console commands: `navis:resource` and `navis:page` write a file of the
//! application's, `navis:user` makes a user of the panel. They come with the panel; an
//! application's own command of the same name takes the place of one.

mod columns;
mod names;
mod page;
mod resource;
mod source;
mod user;

use laravel::console::{Commands, Console};
use laravel::str::Str;

pub use self::user::NewUser;
pub(crate) use self::user::UserMaker;
use crate::panel::State;

/// The width `rustfmt` keeps code to.
const WIDTH: usize = 100;

/// Adds the commands; `navis:user` only to a panel that says how a user is made.
pub(crate) fn register(commands: &mut Commands, makes_users: bool) {
    commands.add::<resource::MakeResource>().add::<page::MakePage>();
    if makes_users {
        commands.add::<user::MakeUser>();
    }
}

/// Says why a command does nothing, and fails it.
fn refuse(console: &mut Console, why: &str) -> u8 {
    console.error(format!("{}.", why.upper_first()));
    1
}

/// Whether a resource or a page may be at `address`: two at one stop the panel at start.
fn check_address(state: &State, address: &str) -> Result<(), String> {
    let settings = &state.0;
    let taken = if settings.resources.contains_key(address) {
        "a resource"
    } else if settings.pages.contains_key(address) {
        "a page"
    } else {
        return Ok(());
    };
    Err(format!(
        "the panel already has {taken} at `{}`",
        settings.url(&format!("/{address}"))
    ))
}

/// Prints the `mod` lines that bring a new file into the application.
fn print_lines(console: &mut Console, source: &source::Source) {
    for (file, line) in source.lines() {
        console.note(format!("Add to `{file}`:"), line);
    }
}

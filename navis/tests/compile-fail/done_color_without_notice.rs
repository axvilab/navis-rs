// A tone belongs to a notice: a `Done` without one has none to set.
use navis::{Color, Done};

fn main() {
    let _ = Done::redirect("/shop").color(Color::Info);
}

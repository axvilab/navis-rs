// A tone belongs to a notice: a `Done` without one has none to set.
use navis::{Done, Tone};

fn main() {
    let _ = Done::redirect("/shop").tone(Tone::Info);
}

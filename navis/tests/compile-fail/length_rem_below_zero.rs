// A length below zero in a `const` is a compile error that says what `rem` takes.
use navis::Length;

const GAP: Length = Length::rem(-1.0);

fn main() {
    let _ = GAP;
}

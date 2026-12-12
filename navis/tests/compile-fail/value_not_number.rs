// Money and the number options take numbers only: a text column is refused.
fn number<T: navis::Numerical>() {}

fn main() {
    number::<String>();
}

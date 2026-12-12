// Money in cents takes whole numbers only: a float is refused.
fn whole<T: navis::WholeNumber>() {}

fn main() {
    whole::<Option<f64>>();
}

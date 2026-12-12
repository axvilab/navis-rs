// The text options take text only: a number is refused.
fn text<T: navis::Textual>() {}

fn main() {
    text::<i64>();
}

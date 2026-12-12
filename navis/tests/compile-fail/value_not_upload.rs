// The upload options take the input struct's files only: a path kept as text is refused.
fn upload<T: navis::Uploaded>() {}

fn main() {
    upload::<Option<String>>();
}

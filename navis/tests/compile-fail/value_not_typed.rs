// A pause before applying is for values typed in a box: an enum is picked.
#[derive(Clone, Copy)]
enum Status {
    Active,
}

fn typed<T: navis::Typed>(_value: T) {}

fn main() {
    typed(Status::Active);
}

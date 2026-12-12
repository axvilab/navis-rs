// A value for a column's values has the column's type: another enum is refused.
#[derive(Clone, Copy)]
enum Status {
    Active,
}

#[derive(Clone, Copy)]
enum Origin {
    Local,
}

fn holds<C: navis::Holds<V>, V>(_value: V) {}

fn main() {
    holds::<Status, _>(Origin::Local);
    holds::<Option<Status>, _>(Origin::Local);
}

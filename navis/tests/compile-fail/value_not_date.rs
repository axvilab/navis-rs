// The date options take dates only: a time of day has none.
use laravel::time::civil::Time;

fn dated<T: navis::Dated>() {}

fn main() {
    dated::<Time>();
}

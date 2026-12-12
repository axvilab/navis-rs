// The time options take values with a time of day: a date has none.
use laravel::time::civil::Date;

fn timed<T: navis::Timed>() {}

fn main() {
    timed::<Option<Date>>();
}

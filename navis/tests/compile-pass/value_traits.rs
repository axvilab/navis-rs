// Every type a value trait names has it, and an `Option` of it; a newtype opts in with one line.
use laravel::db::Json;
use laravel::http::UploadedFile;
use laravel::numeric::Decimal;
use laravel::time::civil::{Date, DateTime, Time};
use laravel::time::{Timestamp, ZonedDateTime};
use navis::{Dated, FilePath, Holds, Numerical, Textual, Timed, Uploaded, WholeNumber};

fn number<T: Numerical>() {}
fn whole<T: WholeNumber>() {}
fn dated<T: Dated>() {}
fn timed<T: Timed>() {}
fn text<T: Textual>() {}
fn path<T: FilePath>() {}
fn upload<T: Uploaded>() {}
fn holds<C: Holds<V>, V>(_value: V) {}

#[derive(Clone, Copy)]
enum Status {
    Active,
}

struct Cents(i64);
impl WholeNumber for Cents {}
impl Numerical for Cents {}

struct Photo(String);
impl FilePath for Photo {}

fn main() {
    number::<i8>();
    number::<u64>();
    number::<f32>();
    number::<f64>();
    number::<Decimal>();
    number::<Option<Decimal>>();
    number::<Cents>();
    number::<Option<Cents>>();
    whole::<i64>();
    whole::<Option<u32>>();
    whole::<Cents>();
    dated::<Timestamp>();
    dated::<ZonedDateTime>();
    dated::<Date>();
    dated::<Option<DateTime>>();
    timed::<Timestamp>();
    timed::<ZonedDateTime>();
    timed::<DateTime>();
    timed::<Option<Time>>();
    text::<String>();
    text::<Option<String>>();
    path::<String>();
    path::<Option<String>>();
    path::<Json<Vec<String>>>();
    path::<Option<Json<Vec<String>>>>();
    path::<Photo>();
    upload::<UploadedFile>();
    upload::<Option<UploadedFile>>();
    upload::<Vec<UploadedFile>>();
    holds::<Status, _>(Status::Active);
    holds::<Option<Status>, _>(Status::Active);
    holds::<String, _>("draft");
    holds::<Option<String>, _>("draft");
    holds::<String, _>(String::from("draft"));
}

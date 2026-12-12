// Every argument of an action's closure is an extractor, as a route handler's, but the input
// struct last.
use laravel::model::model;
use navis::{Action, Done, RecordContext};

#[model]
pub struct User {
    pub id: i64,
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

pub struct Mailer;

fn main() {
    let _ = Action::<Product>::new("Restock")
        .run(async |_cx: RecordContext<User, Product>, _mailer: Mailer| Ok(Done::notice("Restocked")));
}

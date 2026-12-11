// A model is an extractor of its own, bound from the route: a row action takes its record
// through `RecordContext`, not as a bare argument.
use laravel::model::model;
use navis::{Action, Done};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

async fn archive(_product: Product) -> navis::Result<Done> {
    Ok(Done::notice("Archived"))
}

fn main() {
    let _ = Action::<Product>::new("Archive").run(archive);
}

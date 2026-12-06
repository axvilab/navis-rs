// Only an action that asks something has a form to change.
use laravel::model::model;
use navis::Action;

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

fn main() {
    let _ = Action::<Product>::new("Restock").form(|form| form);
}

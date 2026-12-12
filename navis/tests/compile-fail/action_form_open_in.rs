// Where a form opens is a resource's form's setting: an action's opens where the action does.
#![allow(dead_code, unused_imports)]
use laravel::model::{BelongsTo, model};
use navis::block::Callout;
use navis::{Action, Done, Place, RecordContext, Values};

#[model]
pub struct User {
    pub id: i64,
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub stock: i64,
    pub user_id: i64,
    #[belongs_to]
    pub user: BelongsTo<User>,
}

#[laravel::input(fills = Product)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreProduct {
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Restock {
    pub quantity: i64,
    pub note: Option<String>,
}

fn main() {
    let _ = Action::<Product>::new("Restock")
        .run(async |_cx: RecordContext<User, Product>, _restock: Restock| Ok(Done::notice("Restocked")))
        .form(|form| form.open_in(Place::Modal).field(Restock::note));
}

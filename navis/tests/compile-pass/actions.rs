// What the compile-fail cases get wrong, written right.
use laravel::model::model;
use navis::{Action, Color, Done, Notice};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Restock {
    pub quantity: i64,
}

fn main() {
    let _ = Action::<Product>::new("Archive").run(async |_product: Product| Ok(Done::notice("Archived")));
    let _ = Action::<Product>::new("Restock")
        .input::<Restock>()
        .form(|form| form)
        .run(async |_product: Product, _restock: Restock| Ok(Done::notice("Restocked")));
    let _ = Done::redirect("/shop").and_notice(Notice::new("Opened").color(Color::Info).body("In a new tab."));
}

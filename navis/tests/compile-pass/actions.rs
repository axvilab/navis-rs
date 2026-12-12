// What the compile-fail cases get wrong, written right.
use laravel::model::model;
use laravel::prelude::Inject;
use navis::{Action, Color, Done, Notice, PageContext, RecordContext, Values};

#[model]
pub struct User {
    pub id: i64,
}

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Restock {
    pub quantity: i64,
}

pub struct Mailer;

fn main() {
    let _ = Action::<Product>::new("Archive").run(async |_cx: RecordContext<User, Product>| Ok(Done::notice("Archived")));
    let _ = Action::<Product>::new("Restock")
        .run(async |_mailer: Inject<Mailer>, _cx: RecordContext<User, Product>, _restock: Restock| {
            Ok(Done::notice("Restocked"))
        })
        .form(|form| form.field(Restock::quantity).label("Boxes"));
    let _ = Action::<Product>::new("Count")
        .run_many(async |_cx: PageContext<User>, products: Vec<Product>| Ok(Done::notice(products.len().to_string())));
    let _ = Action::<Product>::new("Generate")
        .run_form(async |_cx: PageContext<User>, _: Option<Product>, form: Values<Product>| {
            let name: Option<String> = form.get(Product::name);
            let quantity: Option<i64> = form.get(Restock::quantity);
            Ok(Done::set(Product::name, format!("{name:?} {quantity:?}")))
        })
        .allowed(|cx: &PageContext<User>, product: &Product| product.id == cx.user().id);
    let _ = Done::redirect("/shop").and_notice(Notice::new("Opened").color(Color::Info).body("In a new tab."));
}

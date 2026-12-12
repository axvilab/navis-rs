// What the compile-fail cases get wrong, written right.
use laravel::model::model;
use laravel::prelude::Inject;
use navis::{
    Action, Actions, BulkAction, Color, Done, FieldAction, Filled, Form, Notice, PageContext, Permission,
    RecordContext, RowAction, Shown, Values,
};

#[model]
#[derive(laravel::auth::Authenticatable)]
pub struct User {
    pub id: i64,
    #[serde(skip)]
    pub password: laravel::hash::PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<laravel::auth::RememberToken>,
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

pub struct ProductPolicy;

#[laravel::auth::policy]
impl ProductPolicy {
    pub fn archive(_user: &User, _product: &Product) -> bool {
        true
    }
    pub fn suggest(_user: &User) -> bool {
        true
    }
}

/// A function that makes an action names its kind, not its state.
fn archive() -> impl RowAction<Product> {
    Action::new("Archive")
        .policy(ProductPolicy::archive)
        .on_record()
        .run(async |_cx: RecordContext<User, Product>| Ok(Done::notice("Archived")))
}

fn count() -> impl BulkAction<Product> {
    Action::new("Count")
        .permission(Permission::Delete)
        .run_many(async |_cx: PageContext<User>, products: Vec<Product>| Ok(Done::notice(products.len().to_string())))
}

fn generate() -> impl FieldAction<Product> {
    Action::new("Generate")
        .policy_for_new(ProductPolicy::suggest)
        .run_form(async |_: Option<Product>, form: Values<Product>| {
            let Some(name) = form.get(Product::name) else {
                return Ok(Filled::invalid(Product::name, "Type a name first"));
            };
            Ok(Filled::set(Product::name, format!("{name}!"))
                .and_set(Product::name, "again")
                .and_notice("Generated"))
        })
}

fn actions(actions: Actions<Product>) -> Actions<Product> {
    actions
        .row(archive())
        .row(
            // A row action's options before its run, or after it.
            Action::new("Restock")
                .shown(Shown::Inline)
                .allowed(|cx: &PageContext<User>, product: &Product| product.id == cx.user().id)
                .allowed(|_: &PageContext<User>, product: &Product| !product.name.is_empty())
                .run(async |_mailer: Inject<Mailer>, _cx: RecordContext<User, Product>, _restock: Restock| {
                    Ok(Done::notice("Restocked"))
                })
                .on_record()
                .form(|form| form.field(Restock::quantity).label("Boxes")),
        )
        .row(Action::replicate().except([Product::name]).on_record().shown(Shown::Menu))
        .bulk(count())
        .bulk(
            Action::new("Restock all")
                .run_many(async |_products: Vec<Product>, _restock: Restock| Ok(Done::notice("Restocked")))
                .form(|form| form.field(Restock::quantity)),
        )
}

fn form(form: Form<Product>) -> Form<Product, impl navis::Complete> {
    form.field(Product::name).suffix_action(generate()).prefix_action(
        Action::new("Clear")
            .run_form(async |_: Option<Product>, _: Values<Product>| Ok(Filled::notice("Nothing to clear")))
            .policy_for_new(ProductPolicy::suggest),
    )
}

fn main() {
    let _ = (actions, form);
    let _ = Action::<Product>::new("Generate")
        .run_form(async |_cx: PageContext<User>, _: Option<Product>, form: Values<Product>| {
            let name: Option<String> = form.get(Product::name);
            let quantity: Option<i64> = form.get(Restock::quantity);
            Ok(Filled::set(Product::name, format!("{name:?} {quantity:?}")))
        })
        .allowed(|cx: &PageContext<User>, product: &Product| product.id == cx.user().id);
    // A field's action may still answer with a `Done`.
    let _ = Action::<Product>::new("Open")
        .run_form(async |_: Option<Product>, _: Values<Product>| Ok(Done::redirect("/shop").and_notice("Opened")));
    let _ = Done::redirect("/shop").and_notice(Notice::new("Opened").color(Color::Info).body("In a new tab."));
}

impl navis::PanelUser for User {
    fn name(&self) -> String {
        String::new()
    }
    fn email(&self) -> String {
        String::new()
    }
    fn can_access_panel(&self) -> bool {
        true
    }
}

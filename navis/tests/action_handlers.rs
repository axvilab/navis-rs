//! An action's closure is a handler, as a route's: beside what the panel prepared for it, it
//! takes any of the framework's extractors and the panel's contexts, in any order.
mod support;

use std::sync::Mutex;

use laravel::prelude::{Authenticated, Inject};
use laravel::testing::prelude::*;
use navis::{Action, Actions, Done, FieldAction, Filled, Form, PageContext, RecordContext, Resource, Values};
use support::{Product, User, app_serving, products, sqlite};

/// A service the application binds, for actions to take.
pub struct Stock {
    unit: &'static str,
}

/// What the stock service was given.
static ADDED: Mutex<Vec<String>> = Mutex::new(Vec::new());

impl Stock {
    fn add(&self, product: &Product, amount: i64) {
        ADDED
            .lock()
            .expect("the stock")
            .push(format!("{amount} {} of {}", self.unit, product.name));
    }
}

/// What the restock action asks, read from its closure's last argument.
#[laravel::input]
#[validate(anyone)]
pub struct Restock {
    #[validate(min_value(1))]
    pub amount: i64,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(Action::new("mark-checked").run(async |_: RecordContext<User, Product>| Ok(Done::notice("Checked"))))
            .row(
                Action::new("sign")
                    .label("Sign it")
                    .run(async |cx: RecordContext<User, Product>| {
                        let mut product = cx.record().clone();
                        product
                            .update()
                            .notes(Some(format!("Signed by {}", cx.user().name)))
                            .await?;
                        Ok(Done::notice(cx.text("Signed")))
                    }),
            )
            .row(Action::new("Restock").run(
                async |cx: RecordContext<User, Product>, stock: Inject<Stock>, input: Restock| {
                    stock.add(cx.record(), input.amount);
                    Ok(Done::notice("Restocked"))
                },
            ))
            .row(
                Action::new("Stamp")
                    .allowed(|cx: &PageContext<User>, product: &Product| {
                        cx.user().is_admin && product.status == "active"
                    })
                    .run(async |user: Authenticated<User>, cx: RecordContext<User, Product>| {
                        let mut product = cx.into_record();
                        product
                            .update()
                            .notes(Some(format!("Stamped by {}", user.name)))
                            .await?;
                        Ok(Done::notice("Stamped"))
                    }),
            )
            .bulk(
                Action::new("Count").run_many(async |cx: PageContext<User>, products: Vec<Product>| {
                    Ok(Done::notice(format!("{} counted {}", cx.user().name, products.len())))
                }),
            )
    }
}

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreGadget {
    #[validate(required)]
    pub name: String,
    #[validate(required)]
    pub sku: String,
    pub price_cents: i64,
    pub status: String,
}

/// The same products, with a form whose field's action knows who runs it.
pub struct Gadgets;

#[navis::resource(input = StoreGadget)]
impl Resource for Gadgets {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
            .field(Product::sku)
            .prefix_action(old_fill())
            .suffix_action(Action::new("Initials").run_form(
                async |cx: PageContext<User>, product: Option<Product>, form: Values<Product>| {
                    let initials: String = cx
                        .user()
                        .name
                        .split(' ')
                        .filter_map(|word| word.chars().next())
                        .collect();
                    let name = form.text(Product::name).unwrap_or_default().to_uppercase();
                    let number = product.map_or(0, |product| product.id);
                    Ok(Filled::set(Product::sku, format!("{initials}-{name}-{number}")))
                },
            ))
    }
}

/// The same products, an action narrowed twice: both must allow it.
pub struct Narrowed;

#[navis::resource]
impl Resource for Narrowed {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("narrowed");

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.row(
            Action::new("Restock")
                .allowed(|_: &PageContext<User>, product: &Product| product.status == "active")
                .allowed(|_: &PageContext<User>, product: &Product| product.name != "Product 02")
                .run(async |cx: RecordContext<User, Product>| Ok(Done::notice(cx.record().name.clone()))),
        )
    }
}

/// A field's action written as before 0.5, answering with `Done::set(..)`.
#[allow(deprecated, reason = "the deprecated answer keeps working")]
fn old_fill() -> impl FieldAction<Product> {
    Action::new("Old").run_form(async |_: Option<Product>, _: Values<Product>| Ok(Done::set(Product::sku, "OLD-1")))
}

async fn app() -> laravel::Result<(Application, User, User)> {
    app_serving(
        sqlite(),
        |_| {},
        |services| {
            services.instance(Stock { unit: "boxes" });
        },
    )
    .await
}

#[tokio::test]
async fn a_row_action_knows_who_runs_it() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    products(&app, 1).await?;

    app.post("/admin/products/actions/sign")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_redirect_to("/admin/products");
    app.assert_database_has(
        "products",
        serde_json::json!({ "id": 1, "notes": "Signed by Demo Admin" }),
    )
    .await;
    Ok(())
}

#[tokio::test]
async fn a_row_action_takes_a_service_and_its_input_from_its_closure() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    products(&app, 1).await?;

    // The form comes from the closure's last argument.
    app.post("/admin/products/actions/restock")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_ok()
        .assert_see("name=\"amount\"");
    app.post("/admin/products/actions/restock")
        .acting_as(&admin)
        .form([("records[]", "1"), ("_run", "1"), ("amount", "0")])
        .await
        .assert_status(422);
    app.post("/admin/products/actions/restock")
        .acting_as(&admin)
        .form([("records[]", "1"), ("_run", "1"), ("amount", "5")])
        .await
        .assert_redirect_to("/admin/products");
    assert_eq!(*ADDED.lock().expect("the stock"), ["5 boxes of Product 01"]);
    Ok(())
}

#[tokio::test]
async fn a_bulk_action_takes_a_context_before_its_records() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    products(&app, 3).await?;

    let done = app
        .post("/admin/products/bulk/count")
        .acting_as(&admin)
        .form([("records[]", "1"), ("records[]", "2")])
        .await;
    done.assert_redirect_to("/admin/products");
    app.get("/admin/products")
        .acting_as(&admin)
        .with_cookies_from(&done)
        .await
        .assert_see("Demo Admin counted 2");
    Ok(())
}

#[tokio::test]
async fn allowed_hides_an_action_and_refuses_it() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    products(&app, 3).await?;

    // Product 03 is a draft: no button, and the route refuses it.
    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("formaction=\"/admin/products/actions/stamp\" name=\"records[]\" value=\"1\"")
        .assert_dont_see("formaction=\"/admin/products/actions/stamp\" name=\"records[]\" value=\"3\"");
    app.post("/admin/products/actions/stamp")
        .acting_as(&admin)
        .form([("records[]", "3")])
        .await
        .assert_status(403);
    app.post("/admin/products/actions/stamp")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_redirect_to("/admin/products");
    app.assert_database_has(
        "products",
        serde_json::json!({ "id": 1, "notes": "Stamped by Demo Admin" }),
    )
    .await;
    Ok(())
}

#[tokio::test]
async fn a_fields_action_takes_a_context() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    products(&app, 1).await?;

    app.post("/admin/gadgets/1/fields/sku/initials")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-page-form")
        .form([("name", "Rope"), ("sku", "SKU-001")])
        .await
        .assert_ok()
        .assert_see("value=\"DA-ROPE-1\"");
    Ok(())
}

#[tokio::test]
async fn a_fields_action_may_answer_with_done_as_before() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    products(&app, 1).await?;

    app.post("/admin/gadgets/1/fields/sku/old")
        .acting_as(&admin)
        .header("HX-Request", "true")
        .header("HX-Target", "nv-page-form")
        .form([("name", "Rope"), ("sku", "SKU-001")])
        .await
        .assert_ok()
        .assert_see("value=\"OLD-1\"");
    Ok(())
}

/// `.allowed(..)` given twice: both must allow the action.
#[tokio::test]
async fn two_alloweds_must_both_allow() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    products(&app, 3).await?;

    app.get("/admin/narrowed")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("formaction=\"/admin/narrowed/actions/restock\" name=\"records[]\" value=\"1\"")
        .assert_dont_see("formaction=\"/admin/narrowed/actions/restock\" name=\"records[]\" value=\"2\"")
        .assert_dont_see("formaction=\"/admin/narrowed/actions/restock\" name=\"records[]\" value=\"3\"");
    for refused in ["2", "3"] {
        app.post("/admin/narrowed/actions/restock")
            .acting_as(&admin)
            .form([("records[]", refused)])
            .await
            .assert_status(403);
    }
    app.post("/admin/narrowed/actions/restock")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_redirect_to("/admin/narrowed");
    Ok(())
}

/// A row action's closure that takes the model itself, which the framework would read from the
/// address and not the record the action runs on, stops the application at start.
#[test]
#[should_panic(
    expected = "the row action `Restock` takes `Product` as an argument of its own, which isn't the record it runs on; take `RecordContext<User, Product>` and `cx.record()`"
)]
fn a_closure_of_the_model_itself_is_refused() {
    let _ = Action::<Product>::new("Restock").run(async |_: Product| Ok(Done::notice("Restocked")));
}

/// An action's name is its address; its button says the name in words or its own label.
#[tokio::test]
async fn an_action_has_a_name_and_a_label() -> laravel::Result<()> {
    let (app, admin, _) = app().await?;
    products(&app, 1).await?;

    app.get("/admin/products")
        .acting_as(&admin)
        .await
        .assert_ok()
        .assert_see("Mark checked")
        .assert_see("Sign it");
    app.post("/admin/products/actions/mark-checked")
        .acting_as(&admin)
        .form([("records[]", "1")])
        .await
        .assert_redirect_to("/admin/products");
    Ok(())
}

/// A name of no Latin letters can't make an address: refused where the action is made.
#[test]
#[should_panic(expected = "has no Latin letters in its name")]
fn a_name_without_latin_letters_is_refused() {
    let _ = Action::<Product>::new("Поповнити");
}

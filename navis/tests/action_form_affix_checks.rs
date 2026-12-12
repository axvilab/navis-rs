//! A field's action in an action's form would never show, so the application doesn't start. In a
//! binary of its own: the resource below breaks every app built here.

mod support;

use navis::{Action, Actions, Done, RecordContext, Resource, Values};
use support::{Product, User, sqlite};

#[laravel::input]
#[validate(anyone)]
pub struct Restock {
    pub note: String,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.row(
            Action::new("Restock")
                .run(async |_: RecordContext<User, Product>, _: Restock| Ok(Done::notice("Restocked")))
                .form(|form| {
                    form.field_named("note").suffix_action(
                        Action::new("Suggest")
                            .run_form(async |_: Option<Product>, _: Values<Product>| Ok(Done::notice("Suggested"))),
                    )
                }),
        )
    }
}

#[tokio::test]
#[should_panic(
    expected = "the action `Restock` of `Products` gives the field `note` of its form a `suffix_action`, which an action's form doesn't show"
)]
async fn an_actions_form_has_no_field_actions() {
    let _ = support::app(sqlite()).await;
}

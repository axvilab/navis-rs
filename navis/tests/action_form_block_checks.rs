//! A block among an action's form's fields would never show, so the application doesn't start.
//! In a binary of its own: the resource below breaks every app built here.

mod support;

use navis::block::Text;
use navis::{Action, Actions, Done, RecordContext, Resource};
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
                .form(|form| form.block(Text::new("Count twice")).field_named("note")),
        )
    }
}

#[tokio::test]
#[should_panic(
    expected = "the action `Restock` of `Products` puts a `.block(..)` among its form's fields, which an action's form doesn't show"
)]
async fn an_actions_form_has_no_blocks() {
    let _ = support::app(sqlite()).await;
}

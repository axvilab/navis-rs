//! What only a resource's form does, such as where it opens, does nothing on an action's form, so
//! the application doesn't start. In a binary of its own: the resource below breaks every app
//! built here.

mod support;

use navis::{Action, Actions, Done, Place, Resource};
use support::{Product, sqlite};

#[laravel::input]
#[validate(anyone)]
pub struct Recount {
    pub note: String,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.bulk(
            Action::new("Recount")
                .run_many(async |_: Vec<Product>, _: Recount| Ok(Done::notice("Recounted")))
                .form(|form| form.open_in(Place::Modal)),
        )
    }
}

#[tokio::test]
#[should_panic(
    expected = "the action `Recount` of `Products` sets `create_in`/`edit_in`/`open_in` on its form, which only a resource's form has"
)]
async fn an_actions_form_has_no_resource_options() {
    let _ = support::app(sqlite()).await;
}

//! An action whose question names a placeholder nothing fills stops the application at start.
//! In a binary of its own: the resource below breaks every app built here.

mod support;

use navis::{Action, Actions, Resource};
use support::{Product, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.bulk(
            Action::new("archive")
                .confirm("Archive :title?")
                .run_many(async |_: Vec<Product>| Ok(navis::Done::notice("Archived"))),
        )
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the action `Archive` asks “Archive :title?”, but `:title` names nothing; a bulk action's question may name :count, :label, :plural"
)]
async fn a_placeholder_its_kind_does_not_fill_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

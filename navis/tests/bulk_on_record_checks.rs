//! `.on_record(true)` offers a row action in the record's header; on a bulk action it would do
//! nothing, so the application doesn't start. In a binary of its own: the resource below breaks
//! every app built here.

mod support;

use navis::{Action, Actions, Done, Resource};
use support::{Product, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.bulk(
            Action::new("Count")
                .on_record(true)
                .run_many(async |_: Vec<Product>| Ok(Done::notice("Counted"))),
        )
    }
}

#[tokio::test]
#[should_panic(
    expected = "the bulk action `Count` of `Products` is offered on the record with `.on_record(true)`, which works on row actions only"
)]
async fn a_bulk_action_is_not_offered_on_the_record() {
    let _ = support::app(sqlite()).await;
}

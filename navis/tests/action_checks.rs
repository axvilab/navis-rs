//! A row action runs on one record with `.run(..)`; one written with `.run_many(..)` couldn't
//! run, so the application doesn't start. In a binary of its own: the resource below breaks every
//! app built here.

mod support;

use navis::{Action, Actions, Done, Resource};
use support::{Product, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.row(Action::new("Count").run_many(async |_: Vec<Product>, ()| Ok(Done::notice("Counted"))))
    }
}

#[tokio::test]
#[should_panic(
    expected = "the row action `Count` of `Products` runs with `.run_many(..)`; a row action runs with `.run(..)`"
)]
async fn a_row_action_runs_on_one_record() {
    let _ = support::app(sqlite()).await;
}

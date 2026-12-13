//! A handler that takes the parent of a related list no resource shows stops the application at
//! start: it would never get one. In a binary of its own: the resource below breaks every app
//! built here.
mod support;

use laravel::model::model;
use navis::{Action, Actions, Done, Parent, RecordContext, Resource};
use support::{Product, User, sqlite};

#[model]
pub struct Shelf {
    pub id: i64,
    pub name: String,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.row(
            Action::new("Move").run(
                async |_cx: RecordContext<User, Product>, _shelf: Option<Parent<Shelf>>| Ok(Done::notice("Moved")),
            ),
        )
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: `Products`'s action “Move” takes `Parent<Shelf>`, but no resource of the panel lists `Products` under a `Shelf`"
)]
async fn a_parent_no_list_shows_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

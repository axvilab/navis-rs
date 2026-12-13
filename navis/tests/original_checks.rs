//! A `store` that takes the record a copy starts from, on a resource that creates nothing, stops
//! the application at start. In a binary of its own: the resource below breaks every app built
//! here.
mod support;

use laravel::model::CreateBuilder;
use navis::{Actions, Original, PageContext, Resource};
use support::{Product, User, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    pub name: String,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    async fn store(
        _cx: PageContext<User>,
        _original: Option<Original<Product>>,
        _input: &StoreProduct,
        create: CreateBuilder<Product>,
    ) -> navis::Result<Product> {
        create.await
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions.without_create()
    }
}

#[tokio::test]
#[should_panic(expected = "Navis: `Products`'s `store` takes `Original<Product>`, but `Products` creates no records")]
async fn a_copy_without_create_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

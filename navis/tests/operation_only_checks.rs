//! A field said to be only in the form for a new record, which only the update's input struct
//! has, would be in no form; it stops the application. In a binary of its own: the resource
//! below breaks every app built here.

mod support;

use laravel::model::{CreateBuilder, UpdateBuilder};
use navis::{Form, PageContext, RecordContext, Resource};
use support::{Product, User, sqlite};

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
}

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct UpdateProduct {
    #[validate(required)]
    pub name: String,
    pub notes: Option<String>,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name).field(Product::notes).only_on_create()
    }

    async fn store(
        _cx: PageContext<User>,
        _input: &StoreProduct,
        create: CreateBuilder<Product>,
    ) -> navis::Result<Product> {
        create.await
    }

    async fn update(
        _cx: RecordContext<User, Product>,
        _input: &UpdateProduct,
        update: UpdateBuilder<'_, Product>,
    ) -> navis::Result<()> {
        update.await
    }
}

#[tokio::test]
#[should_panic(
    expected = "Navis: the form of `Products` says `notes` is only_on_create, but only the other form's input struct has it, so no form would show it"
)]
async fn only_on_create_for_a_field_only_the_update_has_stops_the_application() {
    let _ = support::app(sqlite()).await;
}

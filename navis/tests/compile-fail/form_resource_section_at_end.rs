// Under `#[navis::resource]` a resource's `fn form` returns `Form<Product>` as it always did; a
// section with no field after it is still an error, at the return type the attribute completes.
use laravel::model::model;
use navis::{Form, Resource};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    pub name: String,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name).section("More")
    }
}

fn main() {}

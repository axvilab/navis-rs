// A field's action runs on the form as it is; it asks nothing of its own.
use laravel::model::model;
use navis::{Action, Done, Form, Resource, Values};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

#[laravel::input]
#[validate(anyone)]
pub struct Prefix {
    pub prefix: String,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name).suffix_action(
            Action::new("Generate")
                .input::<Prefix>()
                .run_form(async |_: Option<Product>, _: Values<Product>| Ok(Done::set(Product::name, "x"))),
        )
    }
}

fn main() {}

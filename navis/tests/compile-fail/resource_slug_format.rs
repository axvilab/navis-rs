// An address begins and ends with a letter or a digit.
use laravel::model::model;
use navis::Resource;

#[model]
pub struct Product {
    pub id: i64,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
    const SLUG: Option<&'static str> = Some("products-");
}

fn main() {}

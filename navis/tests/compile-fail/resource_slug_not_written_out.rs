// A `SLUG` is written out: the attribute checks it as the code compiles.
use laravel::model::model;
use navis::Resource;

#[model]
pub struct Product {
    pub id: i64,
}

const ADDRESS: &str = "products";

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
    const SLUG: Option<&'static str> = Some(ADDRESS);
}

fn main() {}

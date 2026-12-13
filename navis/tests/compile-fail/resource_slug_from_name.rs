// Without a `SLUG` the resource's name is its address, here the panel's own `related`.
use laravel::model::model;
use navis::Resource;

#[model]
pub struct Product {
    pub id: i64,
}

pub struct Related;

#[navis::resource]
impl Resource for Related {
    type Model = Product;
}

fn main() {}

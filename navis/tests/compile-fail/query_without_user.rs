// A resource's query is about the signed-in user.
use laravel::db::Builder;
use laravel::model::model;
use navis::Resource;

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
}

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;

    fn query(query: Builder<Product>) -> Builder<Product> {
        query
    }
}

fn main() {}

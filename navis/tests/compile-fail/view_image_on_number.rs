// A detail takes the picture as a table's column does: not of a number.
#![allow(dead_code)]
use laravel::db::Json;
use laravel::model::{BelongsTo, model};
use navis::{Complete, RecordView};

#[model]
pub struct Category {
    pub id: i64,
    pub name: String,
}

#[model]
pub struct Product {
    pub id: i64,
    pub photo: Option<String>,
    pub gallery: Json<Vec<String>>,
    pub colour: String,
    pub stock: i64,
    pub category_id: i64,
    #[belongs_to]
    pub category: BelongsTo<Category>,
}

fn view(view: RecordView<Product>) -> RecordView<Product, impl Complete> {
    view.detail(Product::stock).image()
}

fn main() {}

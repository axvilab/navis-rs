// `.disk(..)` on a record's page says where a picture's file is, so it follows `.image()`.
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
    view.detail(Product::photo).badge().disk("s3")
}

fn main() {}

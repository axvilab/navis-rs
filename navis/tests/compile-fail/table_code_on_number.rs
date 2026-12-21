// A number isn't code.
#![allow(dead_code)]
use laravel::db::Json;
use laravel::model::{BelongsTo, model};
use navis::block::CodeLanguage;
use navis::{Complete, Table};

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

fn table(table: Table<Product>) -> Table<Product, impl Complete> {
    table.column(Product::stock).code(CodeLanguage::Text)
}

fn main() {}

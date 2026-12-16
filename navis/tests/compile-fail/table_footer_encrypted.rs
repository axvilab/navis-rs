// The table never shows an encrypted value, nor what stands under it.
#![allow(dead_code)]
use laravel::crypt::Encrypted;
use laravel::model::model;
use navis::Table;

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    #[serde(skip)]
    pub token: Option<Encrypted<String>>,
}

fn table(table: Table<Customer>) -> Table<Customer, impl navis::Complete> {
    table.column(Customer::name).footer_count().column(Customer::token).footer_count()
}

fn main() {}

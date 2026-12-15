// An encrypted value never goes to the table's page, so its cell has nothing to edit.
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
    table.column(Customer::name).editable().column(Customer::token).editable()
}

fn main() {}

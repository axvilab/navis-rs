// An encrypted value is never the same twice, and the table doesn't show it.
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
    table.group_rows_by(Customer::name).group_rows_by(Customer::token)
}

fn main() {}

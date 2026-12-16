//! What `navis:resource Supplier` writes.

use laravel::time::civil::Date;
use navis::Resource;

use super::Supplier;

#[laravel::input(fills = Supplier)]
#[validate(anyone)]
pub struct StoreSupplier {
    #[validate(required)]
    pub name: String,
    pub email: Option<String>,
    pub credit_limit_cents: i64,
    pub partner_since: Option<Date>,
    pub is_active: bool,
}

pub struct Suppliers;

#[navis::resource(input = StoreSupplier)]
impl Resource for Suppliers {
    type Model = Supplier;
}

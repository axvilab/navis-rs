use navis::{Currency, Form, Icon, Resource, Table};

use laravel::model::model;
use laravel::time::Timestamp;
use laravel::time::civil::Date;

#[model]
pub struct Supplier {
    pub id: i64,
    pub name: String,
    pub email: Option<String>,
    pub credit_limit_cents: i64,
    pub partner_since: Option<Date>,
    pub is_active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[laravel::input(fills = Supplier)]
#[validate(anyone)]
pub struct StoreSupplier {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(email)]
    pub email: Option<String>,
    #[validate(min_value(0))]
    pub credit_limit_cents: i64,
    pub partner_since: Option<Date>,
    pub is_active: bool,
}

pub struct Suppliers;

#[navis::resource(input = StoreSupplier)]
impl Resource for Suppliers {
    type Model = Supplier;
    const ICON: Icon = Icon::Truck;

    fn table(table: Table<Supplier>) -> Table<Supplier> {
        table
            .column(Supplier::name)
            .searchable()
            .sortable()
            .column(Supplier::email)
            .copyable()
            .column(Supplier::credit_limit_cents)
            .label("Credit limit")
            .money_minor(Currency::USD)
            .sortable()
            .column(Supplier::partner_since)
            .column(Supplier::is_active)
            .label("Active")
            .filter(Supplier::is_active)
    }

    fn form(form: Form<Supplier>) -> Form<Supplier> {
        form.field(Supplier::name)
            .field(Supplier::email)
            .field(Supplier::credit_limit_cents)
            .label("Credit limit")
            .money_minor(Currency::USD)
            .field(Supplier::partner_since)
            .field(Supplier::is_active)
            .label("Active")
    }
}

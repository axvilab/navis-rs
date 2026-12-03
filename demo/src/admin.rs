//! The shop's resources in the panel.

use laravel::auth::policy;
use laravel::time::civil::Date;
use navis::{Color, Direction, Icon, Resource, Table};

use crate::models::{Category, Product, Status, User};

/// What the product form may write.
#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(required, max_length(20))]
    pub sku: String,
    pub category: Category,
    #[validate(min_value(0))]
    pub price_cents: i64,
    #[validate(min_value(0))]
    pub stock: i32,
    pub status: Status,
    pub is_featured: bool,
    pub released_on: Option<Date>,
}

pub struct Products;

#[navis::resource(input = StoreProduct)]
impl Resource for Products {
    type Model = Product;
    const ICON: Icon = Icon::Package;
    const GROUP: Option<&'static str> = Some("Shop");

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .searchable()
            .sortable()
            .column(Product::sku)
            .label("SKU")
            .searchable()
            .copyable()
            .column(Product::category)
            .badge()
            .sortable()
            .column(Product::price_cents)
            .label("Price")
            .money_minor("USD")
            .sortable()
            .column(Product::stock)
            .numeric(0)
            .sortable()
            .column(Product::status)
            .badge()
            .color(Status::Active, Color::Success)
            .color(Status::Draft, Color::Warning)
            .color(Status::Archived, Color::Gray)
            .column(Product::is_featured)
            .label("Featured")
            .column(Product::released_on)
            .label("Released")
            .placeholder("Not yet")
            .sortable()
            .column(Product::updated_at)
            .label("Updated")
            .since()
            .default_sort(Product::name, Direction::Ascending)
    }
}

/// Generated from the model: every column the model shows. Its policy lets admins delete anyone
/// but themselves.
pub struct Users;

pub struct UserPolicy;

#[policy]
impl UserPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin
    }
    pub fn create(user: &User) -> bool {
        user.is_admin
    }
    pub fn update(user: &User, _other: &User) -> bool {
        user.is_admin
    }
    pub fn delete(user: &User, other: &User) -> bool {
        user.is_admin && user.id != other.id
    }
}

#[navis::resource(policy = UserPolicy)]
impl Resource for Users {
    type Model = User;
    const ICON: Icon = Icon::Users;
}

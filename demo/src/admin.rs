//! The shop's resources in the panel.

use laravel::auth::policy;
use laravel::http::UploadedFile;
use laravel::time::civil::Date;
use navis::{Color, Direction, Form, Icon, Place, Resource, Table};

use std::collections::BTreeMap;

use crate::models::{BoxItem, Category, Finish, Product, Status, User};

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
    #[validate(max_length(10_000))]
    pub description: Option<String>,
    #[fill(skip)]
    #[validate(image, max_kilobytes(4096))]
    pub photo: Option<UploadedFile>,
    #[fill(skip)]
    #[validate(max_items(8), each(image, max_kilobytes(4096)))]
    pub gallery: Vec<UploadedFile>,
    #[fill(skip)]
    #[validate(max_items(8), distinct, each(max_length(24)))]
    pub tags: Vec<String>,
    #[fill(skip)]
    pub finishes: Vec<Finish>,
    #[fill(skip)]
    #[validate(max_items(20))]
    pub contents: Vec<BoxItem>,
    #[fill(skip)]
    #[validate(each(max_length(60)))]
    pub specs: BTreeMap<String, String>,
}

pub struct Products;

#[navis::resource(input = StoreProduct, files(photo, gallery), json(tags, finishes, contents, specs))]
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
            .placeholder("products-not-released")
            .sortable()
            .column(Product::updated_at)
            .label("Updated")
            .since()
            .default_sort(Product::name, Direction::Ascending)
    }

    fn form(form: Form<Product>) -> Form<Product> {
        form.create_in(Place::Modal)
            .edit_in(Place::Drawer)
            .field(Product::sku)
            .label("SKU")
            .helper("products-sku-help")
            .section("products-price-and-stock")
            .field(Product::price_cents)
            .label("Price")
            .money_minor("USD")
            .section("products-visibility")
            .section_description("products-visibility-help")
            .field(Product::status)
            .field(Product::is_featured)
            .label("Featured")
            .helper("products-featured-help")
            .field(Product::released_on)
            .label("Released")
            .visible_when(Product::status, Status::Active)
            .section("products-details")
            .section_description("products-details-help")
            .field(Product::description)
            .markdown()
            .field(Product::tags)
            .helper("products-tags-help")
            .field(Product::finishes)
            .field(Product::contents)
            .field(Product::specs)
            .field(Product::photo)
            .accept("image/*")
            .helper("products-photo-help")
            .wide()
            .field(Product::gallery)
            .accept("image/*")
            .helper("products-gallery-help")
            .wide()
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

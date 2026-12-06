//! The shop's resources in the panel.

use laravel::auth::policy;
use laravel::http::UploadedFile;
use laravel::time::civil::Date;
use navis::{Color, Currency, Direction, FileKind, Form, Icon, Place, Resource, Table};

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
            .description(|product: &Product| product.sku.clone())
            .tooltip(|product: &Product| first_line(product.description.as_deref()))
            .column(Product::sku)
            .label("SKU")
            .searchable()
            .copyable()
            .hidden_by_default()
            .column(Product::category)
            .badge()
            .sortable()
            .icon_for(Category::Rope, Icon::Cable)
            .icon_for(Category::Anchors, Icon::Anchor)
            .icon_for(Category::Navigation, Icon::Compass)
            .icon_for(Category::Safety, Icon::LifeBuoy)
            .group("Price and stock", |group| {
                group
                    .column(Product::price_cents)
                    .label("Price")
                    .money_minor(Currency::USD)
                    .sortable()
                    .column(Product::stock)
                    .numeric(0)
                    .sortable()
                    .toggleable()
                    .computed("stock_value", |product: &Product| {
                        product.price_cents * i64::from(product.stock)
                    })
                    .label("Stock value")
                    .money_minor(Currency::USD)
                    .hidden_by_default()
            })
            .column(Product::status)
            .badge()
            .color(Status::Active, Color::Success)
            .color(Status::Draft, Color::Warning)
            .color(Status::Archived, Color::Gray)
            .column(Product::is_featured)
            .label("Featured")
            .toggleable()
            .column(Product::released_on)
            .label("Released")
            .placeholder("Not yet")
            .sortable()
            .toggleable()
            .column(Product::updated_at)
            .label("Updated")
            .since()
            .hidden_by_default()
            .reorderable_columns()
            .filter(Product::status)
            .filter(Product::category)
            .filter(Product::is_featured)
            .filter(Product::price_cents)
            .filter(Product::released_on)
            .filter(Product::updated_at)
            .default_sort(Product::name, Direction::Ascending)
    }

    fn form(form: Form<Product>) -> Form<Product> {
        form.create_in(Place::Modal)
            .edit_in(Place::Drawer)
            .field(Product::sku)
            .label("SKU")
            .helper("Printed on the label; it can't be reused.")
            .section("Price and stock")
            .field(Product::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .section("Visibility")
            .section_description("Who sees the product in the shop, and since when.")
            .field(Product::status)
            .field(Product::is_featured)
            .label("Featured")
            .helper("Shown on the shop's front page.")
            .field(Product::released_on)
            .label("Released")
            .visible_when(Product::status, Status::Active)
            .section("Details")
            .section_description("What the shop page shows under the photo.")
            .field(Product::description)
            .markdown()
            .field(Product::tags)
            .helper("Words people search the shop by.")
            .field(Product::finishes)
            .field(Product::contents)
            .field(Product::specs)
            .label("Specifications")
            .field(Product::photo)
            .accept(FileKind::Image)
            .helper("PNG, JPG or WebP, up to 4 MB.")
            .wide()
            .field(Product::gallery)
            .accept(FileKind::Image)
            .helper("Up to 8 more photos, 4 MB each.")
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

/// The first line of a text, for a tooltip; nothing when there is no text.
fn first_line(text: Option<&str>) -> String {
    text.and_then(|text| text.lines().find(|line| !line.trim().is_empty()))
        .map(|line| line.trim_start_matches(['#', ' ']).to_owned())
        .unwrap_or_default()
}

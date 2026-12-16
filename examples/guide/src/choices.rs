//! The code of `docs/fields/choices.md`.

use laravel::Enum;
use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use navis::{Color, Form, Icon, Resource, Table};
use serde::{Deserialize, Serialize};

#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub is_featured: bool,
    pub category: Category,
    pub origin: Option<Origin>,
    pub status: Status,
    pub delivery: Delivery,
    pub size: Option<Size>,
    pub finishes: Json<Vec<Finish>>,
    pub ships_to: Json<Vec<Origin>>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    Active,
    Archived,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Rope,
    Anchors,
    Navigation,
    Safety,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Delivery {
    CourierToTheDoor,
    PickupPoint,
    FreightOnAPallet,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    Galvanized,
    Polished,
    Painted,
    Tarred,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    EightMillimetres,
    TwelveMillimetres,
    SixteenMillimetres,
    FiveKilograms,
    TenKilograms,
}

impl Category {
    /// The sizes a product of this category comes in.
    fn sizes(self) -> Vec<Size> {
        match self {
            Self::Rope => vec![
                Size::EightMillimetres,
                Size::TwelveMillimetres,
                Size::SixteenMillimetres,
            ],
            Self::Anchors => vec![Size::FiveKilograms, Size::TenKilograms],
            Self::Navigation | Self::Safety => Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    Denmark,
    Finland,
    France,
    Germany,
    Italy,
    Japan,
    Netherlands,
    Norway,
    Poland,
    Portugal,
    Spain,
    Sweden,
    Ukraine,
}

#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required)]
    pub name: String,
    pub is_featured: bool,
    pub category: Category,
    pub origin: Option<Origin>,
    pub status: Status,
    pub delivery: Delivery,
    pub size: Option<Size>,
    #[fill(skip)]
    pub finishes: Vec<Finish>,
    #[fill(skip)]
    pub ships_to: Vec<Origin>,
}

pub struct Products;

#[navis::resource(input = StoreProduct, json(finishes, ships_to))]
impl Resource for Products {
    type Model = Product;
    const ICON: Icon = Icon::Package;

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .column(Product::status)
            .badge()
            .icon_for(Status::Draft, Icon::Pencil)
            .icon_for(Status::Active, Icon::CircleCheck)
            .icon_for(Status::Archived, Icon::Archive)
            .color_for(Status::Active, Color::Success)
    }

    fn form(form: Form<Product>) -> Form<Product> {
        form.field(Product::name)
            .field(Product::is_featured)
            .label("Featured")
            .helper("Shown on the shop's front page.")
            .field(Product::category)
            .field(Product::origin)
            .field(Product::status)
            .buttons()
            .field(Product::delivery)
            .radio()
            .field(Product::size)
            .choices_for(Product::category, |category: Category| category.sizes())
            .field(Product::finishes)
            .field(Product::ships_to)
            .label("Ships to")
    }
}

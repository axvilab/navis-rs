use std::collections::BTreeMap;

use laravel::Enum;
use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken, TwoFactorCredentials};
use laravel::crypt::Encrypted;
use laravel::db::Json;
use laravel::hash::PasswordHash;
use laravel::model::{
    BelongsTo, BelongsToMany, HasMany, HasManyThrough, HasOneThrough, MorphMany, MorphTo, MorphType, join_row, model,
    morph,
};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

/// Someone who may sign in. Only admins may enter the panel, once they have verified their
/// email address.
#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[default]
    pub is_admin: bool,
    /// Sees what the shop pays for its products.
    #[default]
    pub sees_costs: bool,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[serde(skip)]
    pub two_factor: Option<Encrypted<TwoFactorCredentials>>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

impl navis::PanelUser for User {
    fn name(&self) -> String {
        self.name.clone()
    }

    fn email(&self) -> String {
        self.email.clone()
    }

    fn can_access_panel(&self) -> bool {
        self.is_admin
    }
}

/// Something the shop sells.
#[model]
pub struct Product {
    pub id: i64,
    pub name: String,
    pub sku: String,
    pub category: Category,
    pub price_cents: i64,
    /// What the shop pays for it.
    pub cost_cents: Option<i64>,
    #[default]
    pub stock: i32,
    pub status: Status,
    #[default]
    pub is_featured: bool,
    pub released_on: Option<Date>,
    /// Where it is made.
    pub origin: Option<Origin>,
    /// When its sale price ends.
    pub sale_ends_at: Option<Timestamp>,
    pub photo: Option<String>,
    /// More photos, shown under the main one.
    pub gallery: Option<Json<Vec<String>>>,
    /// What the shop page says about it, in markdown.
    pub description: Option<String>,
    /// Words people search the shop by.
    pub tags: Option<Json<Vec<String>>>,
    pub finishes: Option<Json<Vec<Finish>>>,
    /// What comes in the box.
    pub contents: Option<Json<Vec<BoxItem>>>,
    /// Named details: length, colour, load.
    pub specs: Option<Json<BTreeMap<String, String>>>,
    /// The collections the shop shows it in.
    #[belongs_to_many]
    pub collections: BelongsToMany<Collection, Placement>,
    #[morph_many(Note::about)]
    pub notes: MorphMany<Note>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// Products the shop shows together, such as "New arrivals".
#[model]
pub struct Collection {
    pub id: i64,
    pub name: String,
    /// The colour of its labels in the shop, as `#1f7a4d`.
    pub color: Option<String>,
    /// Its place in the shop; a new one, without any yet, comes last.
    pub position: Option<i32>,
    #[belongs_to_many]
    pub products: BelongsToMany<Product, Placement>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// How a product sits in a collection: first in line when featured.
#[join_row(table = "collection_product")]
pub struct Placement {
    #[default]
    pub featured: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
pub enum Category {
    Rope,
    Anchors,
    Navigation,
    Safety,
}

/// The country a product is made in.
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

/// What a product's metal parts are made of.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Finish {
    Galvanized,
    Stainless,
    Bronze,
    Brass,
}

/// One thing in a product's box.
#[laravel::input]
#[derive(Clone, Debug, PartialEq, Serialize, laravel::db::Json)]
pub struct BoxItem {
    #[validate(required, max_length(60))]
    pub item: String,
    #[validate(min_value(1))]
    pub quantity: i64,
    pub spare: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Active,
    Draft,
    Archived,
}

/// Someone who buys from the shop.
#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub city: String,
    #[has_many]
    pub orders: HasMany<Order>,
    /// Everything the customer bought, on any order.
    #[has_many_through(Customer::orders, Order::lines)]
    pub lines: HasManyThrough<OrderLine>,
    /// The last thing the customer bought.
    #[has_one_through(Customer::orders, Order::lines, latest_of_many)]
    pub last_purchase: HasOneThrough<Option<OrderLine>>,
    /// What the customer would like to buy.
    #[belongs_to_many(table = "wishlists")]
    pub wishlist: BelongsToMany<Product>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// Where a customer's parcels go: one customer may have several.
#[model(table = "addresses")]
pub struct Address {
    pub id: i64,
    pub customer_id: i64,
    pub street: String,
    pub city: String,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
    /// The orders that go there.
    #[has_many]
    pub orders: HasMany<Order>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// What a customer bought, and where it is on its way.
#[model]
pub struct Order {
    pub id: i64,
    pub number: String,
    pub customer_id: i64,
    /// Which of the customer's addresses it goes to.
    pub address_id: Option<i64>,
    pub status: OrderStatus,
    pub total_cents: i64,
    pub placed_at: Timestamp,
    #[belongs_to]
    pub customer: BelongsTo<Customer>,
    #[belongs_to]
    pub address: BelongsTo<Option<Address>>,
    #[has_many]
    pub lines: HasMany<OrderLine>,
    #[morph_many(Note::about)]
    pub notes: MorphMany<Note>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// What the shop's people write down for each other about a product or an order.
#[model]
pub struct Note {
    pub id: i64,
    pub body: String,
    pub about_type: MorphType<Noted>,
    pub about_id: i64,
    #[morph_to]
    pub about: MorphTo<Noted>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// What a note may be about.
#[morph]
pub enum Noted {
    Product(Product),
    Order(Order),
}

/// One product on an order: how many, at what price each.
#[model]
pub struct OrderLine {
    pub id: i64,
    pub order_id: i64,
    pub product_id: i64,
    pub quantity: i32,
    pub price_cents: i64,
    #[belongs_to]
    pub order: BelongsTo<Order>,
    #[belongs_to]
    pub product: BelongsTo<Product>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum OrderStatus {
    Placed,
    Paid,
    Shipped,
    Delivered,
    Cancelled,
}

use laravel::db::seeder;
use laravel::model::create;
use laravel::time::civil::date;

use crate::models::{Category, Origin, Product, Status, User};

/// The demo's data: two accounts and a shop's worth of products.
#[seeder(default)]
pub async fn demo() -> laravel::Result<()> {
    users().await?;
    products().await
}

/// An admin who may enter the panel and a customer who may not.
async fn users() -> laravel::Result<()> {
    for (name, email, is_admin) in [
        ("Demo Admin", "demo@example.com", true),
        ("Casey Customer", "customer@example.com", false),
    ] {
        User::first_or_create(
            User::email.eq(email),
            create!(User {
                name,
                is_admin,
                password: "demo",
                ..
            }),
        )
        .await?;
    }
    Ok(())
}

const CATEGORIES: [Category; 4] = [
    Category::Rope,
    Category::Anchors,
    Category::Navigation,
    Category::Safety,
];
const ORIGINS: [Origin; 13] = [
    Origin::Denmark,
    Origin::Finland,
    Origin::France,
    Origin::Germany,
    Origin::Italy,
    Origin::Japan,
    Origin::Netherlands,
    Origin::Norway,
    Origin::Poland,
    Origin::Portugal,
    Origin::Spain,
    Origin::Sweden,
    Origin::Ukraine,
];
const NAMES: [&str; 12] = [
    "Braided dock line",
    "Admiralty anchor",
    "Brass compass",
    "Life jacket",
    "Mooring rope",
    "Folding grapnel",
    "Chart plotter",
    "Signal flare",
    "Halyard",
    "Plough anchor",
    "Sextant",
    "Throw bag",
];

/// Sixty products, the same on every run.
async fn products() -> laravel::Result<()> {
    if Product::query().count().await? > 0 {
        return Ok(());
    }
    for number in 0..60_i64 {
        let at = usize::try_from(number).unwrap_or(0);
        let size = ["S", "M", "L", "XL", "XXL"][at / NAMES.len()];
        create!(Product {
            name: format!("{} {size}", NAMES[at % NAMES.len()]),
            sku: format!("HS-{:04}", 1000 + number * 7),
            category: CATEGORIES[at % CATEGORIES.len()],
            origin: (number % 9 != 0).then(|| ORIGINS[(at * 5) % ORIGINS.len()]),
            price_cents: 1_299 + number * 1_875,
            stock: i32::try_from((number * 37) % 240).unwrap_or(0),
            status: [
                Status::Active,
                Status::Active,
                Status::Draft,
                Status::Active,
                Status::Archived
            ][at % 5],
            is_featured: number % 6 == 0,
            released_on: (number % 7 != 0).then(|| date(2026, i8::try_from(number % 12 + 1).unwrap_or(1), 5)),
        })
        .await?;
    }
    Ok(())
}

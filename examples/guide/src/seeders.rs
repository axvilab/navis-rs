use laravel::db::seeder;
use laravel::model::create;
use laravel::time::civil::date;

use crate::choices::{Category, Delivery, Finish, Origin, Product, Size, Status};
use crate::start::Supplier;
use crate::user::User;

/// One account and the records the pictures show.
#[seeder(default)]
pub async fn guide() -> laravel::Result<()> {
    create!(User {
        name: "Demo Admin",
        email: "demo@example.com",
        password: "demo"
    })
    .await?;

    create!(Product {
        name: "Braided dock line",
        is_featured: true,
        category: Category::Rope,
        origin: Some(Origin::Norway),
        status: Status::Active,
        delivery: Delivery::PickupPoint,
        size: Some(Size::TwelveMillimetres),
        finishes: vec![Finish::Galvanized, Finish::Polished],
        ships_to: vec![
            Origin::Denmark,
            Origin::Norway,
            Origin::Poland,
            Origin::Sweden,
            Origin::Ukraine
        ],
    })
    .await?;

    for (name, email, credit_limit_cents, partner_since, is_active) in [
        (
            "Baltic Ropeworks",
            Some("orders@baltic-ropeworks.example"),
            1_250_000,
            Some(date(2019, 4, 2)),
            true,
        ),
        (
            "Harbour & Sons",
            Some("sales@harbour-sons.example"),
            400_000,
            Some(date(2022, 9, 15)),
            true,
        ),
        ("Nordic Anchors", None, 875_050, Some(date(2016, 1, 20)), true),
        ("Old Pier Chandlery", Some("hello@old-pier.example"), 0, None, false),
    ] {
        create!(Supplier {
            name,
            email: email.map(str::to_owned),
            credit_limit_cents,
            partner_since,
            is_active,
        })
        .await?;
    }

    Ok(())
}

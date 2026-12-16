use laravel::db::seeder;
use laravel::model::create;
use laravel::time::civil::{date, time};

use crate::choices::{Category, Delivery, Finish, Origin, Product, Size, Status};
use crate::start::Supplier;
use crate::user::User;
use crate::values::Voyage;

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

    create!(Voyage {
        name: "Gdansk to Rotterdam",
        port: "Gdansk",
        cargo: "40 coils of mooring line\n12 anchors, 16 kg\n6 crates of brass fittings".to_owned(),
        report:
            "## Weather\n\nCalm until **Skagen**, then wind from the west.\n\n- fuel taken in Skagen\n- one fender lost"
                .to_owned(),
        crew: 7,
        distance: 742.5,
        freight_cents: 1_245_000,
        departs_on: date(2026, 5, 14),
        boards_at: time(6, 30, 0, 0),
        arrives_at: "2026-05-17T14:20:00Z".parse::<laravel::time::Timestamp>()?,
    })
    .await?;

    Ok(())
}

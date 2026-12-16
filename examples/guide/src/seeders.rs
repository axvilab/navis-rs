use laravel::db::seeder;
use laravel::model::create;
use laravel::storage;
use laravel::time::civil::{date, time};

use crate::bookings::{Booking, BookingStatus};
use crate::choices::{Category, Delivery, Finish, Origin, Product, Size, Status};
use crate::kits::{Kit, KitItem};
use crate::shipments::{Shipment, ShipmentStatus};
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

    create!(Booking {
        reference: "HX42KQ7P",
        guest: "Ann Archer",
        status: BookingStatus::Cancelled,
        reason: "The ferry is full".to_owned(),
        deposit_cents: 12_000,
        notes: "Asked for a cabin with a window.".to_owned(),
    })
    .await?;

    for (number, supplier_id, status, port, crates, total_cents, sent_on) in [
        (
            "S-1041",
            1,
            ShipmentStatus::Delivered,
            "Rotterdam",
            40,
            1_284_000,
            Some(date(2026, 4, 2)),
        ),
        (
            "S-1042",
            2,
            ShipmentStatus::Delivered,
            "Gdansk",
            12,
            318_050,
            Some(date(2026, 4, 9)),
        ),
        (
            "S-1043",
            1,
            ShipmentStatus::Lost,
            "Bergen",
            3,
            74_900,
            Some(date(2026, 4, 15)),
        ),
        (
            "S-1044",
            3,
            ShipmentStatus::AtSea,
            "Odesa",
            26,
            902_000,
            Some(date(2026, 5, 6)),
        ),
        (
            "S-1045",
            2,
            ShipmentStatus::AtSea,
            "Rotterdam",
            8,
            211_300,
            Some(date(2026, 5, 11)),
        ),
        ("S-1046", 3, ShipmentStatus::Packing, "Gdansk", 15, 467_500, None),
    ] {
        create!(Shipment {
            number,
            supplier_id,
            status,
            port,
            crates,
            total_cents,
            sent_on,
            is_insured: crates > 10,
        })
        .await?;
    }

    let disk = storage::disk("public")?;
    for (path, picture) in PICTURES {
        disk.put(path, *picture).await?;
    }
    let item = |item: &str, quantity, spare| KitItem {
        item: item.to_owned(),
        quantity,
        spare,
    };
    create!(Kit {
        name: "Mooring kit",
        supplier_id: 1,
        photo: PICTURES[0].0.to_owned(),
        gallery: vec![PICTURES[1].0.to_owned(), PICTURES[2].0.to_owned()],
        tags: vec!["mooring".to_owned(), "harbour".to_owned(), "gift".to_owned()],
        contents: vec![item("Dock line, 10 m", 2, false), item("Shackle", 4, true)],
        specs: [("Weight", "6.5 kg"), ("Breaking load", "3 200 kg")]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .into_iter()
            .collect::<std::collections::BTreeMap<_, _>>(),
    })
    .await?;

    Ok(())
}

/// Where each picture goes on the disk. They are the demo's.
const PICTURES: &[(&str, &[u8])] = &[
    (
        "kits/mooring-rope.png",
        include_bytes!("../../../demo/database/seeders/photos/mooring-rope.png"),
    ),
    (
        "kits/braided-dock-line.png",
        include_bytes!("../../../demo/database/seeders/photos/braided-dock-line.png"),
    ),
    (
        "kits/plough-anchor.png",
        include_bytes!("../../../demo/database/seeders/photos/plough-anchor.png"),
    ),
];

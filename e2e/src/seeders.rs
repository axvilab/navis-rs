use laravel::db::seeder;
use laravel::model::create;
use laravel::time::civil::date;

use crate::cargo::Town;
use crate::fields::{Harbor, Kind};
use crate::rows::Entry;
use crate::trips::{Boat, Engine, Trip};
use crate::user::User;
use crate::work::Task;

/// Two accounts, three harbours, and ten tasks, and 45 entries: 15 of each kind, every fifth not sent.
#[seeder(default)]
pub async fn everything() -> laravel::Result<()> {
    create!(User {
        name: "Test Admin",
        email: "admin@example.com",
        password: "e2e-password"
    })
    .await?;
    // Signs in with a phone too, once its test turned that on.
    create!(User {
        name: "Phone Owner",
        email: "phone@example.com",
        password: "e2e-password"
    })
    .await?;
    for name in ["Gdansk", "Odesa", "Rotterdam"] {
        create!(Harbor { name }).await?;
    }
    for name in ["North", "South"] {
        create!(Trip {
            name,
            harbor_id: 1,
            boat: Boat::Canoe,
            engine: Engine::Paddle,
            is_long: false
        })
        .await?;
    }
    for at in 1..=120 {
        create!(Town {
            name: format!("Town {at:03}")
        })
        .await?;
    }
    // One set of tasks for each test that changes them.
    for (at, title) in (1..).zip([
        "Paint", "Weld", "Sweep", "Load", "Moor", "Splice", "Oil", "Scrub", "Sew", "Tar",
    ]) {
        create!(Task {
            title,
            is_done: false,
            position: Some(at),
            harbor_id: 1
        })
        .await?;
    }
    create!(Task {
        title: "Patch",
        is_done: false,
        position: Some(11),
        harbor_id: 2
    })
    .await?;
    let kinds = [Kind::Rope, Kind::Anchor, Kind::Compass];
    for (at, kind) in (1..=45_i32).zip(kinds.into_iter().cycle()) {
        create!(Entry {
            number: format!("E-{at:03}"),
            kind,
            quantity: at,
            amount_cents: i64::from(at) * 100,
            sent_on: (at % 5 != 0).then(|| date(2026, 6, 15)),
            is_paid: at % 2 == 0,
        })
        .await?;
    }
    Ok(())
}

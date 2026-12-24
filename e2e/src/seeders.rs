use laravel::db::seeder;
use laravel::model::create;
use laravel::time::civil::date;

use crate::fields::{Harbor, Kind};
use crate::rows::Entry;
use crate::user::User;

/// One account, three harbours, and 45 entries: 15 of each kind, every fifth not sent.
#[seeder(default)]
pub async fn everything() -> laravel::Result<()> {
    create!(User {
        name: "Test Admin",
        email: "admin@example.com",
        password: "e2e-password"
    })
    .await?;
    for name in ["Gdansk", "Odesa", "Rotterdam"] {
        create!(Harbor { name }).await?;
    }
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

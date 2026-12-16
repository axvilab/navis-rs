use laravel::db::{Json, seeder};
use laravel::model::create;

use crate::choices::{Category, Delivery, Finish, Origin, Product, Size, Status};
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
        finishes: Json(vec![Finish::Galvanized, Finish::Polished]),
        ships_to: Json(vec![
            Origin::Denmark,
            Origin::Norway,
            Origin::Poland,
            Origin::Sweden,
            Origin::Ukraine
        ]),
    })
    .await?;

    Ok(())
}

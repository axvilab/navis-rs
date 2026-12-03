use laravel::db::seeder;
use laravel::model::create;

use crate::models::User;

/// The demo's two accounts: an admin who may enter the panel and a customer who may not.
#[seeder(default)]
pub async fn users() -> laravel::Result<()> {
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

use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model;
use navis::Panel;

use crate::models::User;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(
                Panel::<User>::new()
                    .brand("Harbor Supplies")
                    .languages(["en", "uk"])
                    .translations("en", include_str!("../lang/en.ftl"))
                    .translations("uk", include_str!("../lang/uk.ftl"))
                    .timezone("Europe/Kyiv"),
            );
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/", async || "Harbor Supplies. The panel is at /admin.");
            });
        })
}

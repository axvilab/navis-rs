use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model;
use laravel::time::tz::TimeZone;
use navis::{Language, Panel};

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
                    .languages(Language::built_in())
                    .translations(Language::Uk, include_str!("../lang/uk.json"))
                    .translations(Language::De, include_str!("../lang/de.json"))
                    .translations(Language::Es, include_str!("../lang/es.json"))
                    .translations(Language::Pl, include_str!("../lang/pl.json"))
                    .timezone(TimeZone::get("Europe/Kyiv").expect("the bundled time zone database has Europe/Kyiv")),
            );
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/", async || "Harbor Supplies. The panel is at /admin.");
            });
        })
}

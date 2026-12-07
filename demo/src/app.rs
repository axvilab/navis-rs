use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model;
use laravel::time::tz::TimeZone;
use navis::{Language, Panel};

use crate::models::User;

laravel::db::migrations!(fn migrations = "database/migrations");

/// The application, or what is wrong with its settings.
pub fn configure() -> laravel::Result<ApplicationBuilder> {
    let kyiv = TimeZone::get("Europe/Kyiv")?;
    Ok(Application::configure()
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(
                Panel::<User>::new()
                    .brand("Harbor Supplies")
                    .languages(Language::built_in())
                    .translations(Language::En, include_str!("../lang/en.json"))
                    .translations(Language::Uk, include_str!("../lang/uk.json"))
                    .translations(Language::De, include_str!("../lang/de.json"))
                    .translations(Language::Es, include_str!("../lang/es.json"))
                    .translations(Language::Pl, include_str!("../lang/pl.json"))
                    .timezone(kyiv),
            );
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/", async || "Harbor Supplies. The panel is at /admin.");
            });
        }))
}

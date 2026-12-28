use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model;
use navis::{Density, Language, Navigation, Panel};

use crate::user::User;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> laravel::Result<ApplicationBuilder> {
    Ok(Application::configure()
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>().discover("navis");
        })
        .with_providers(|providers| {
            let panel = Panel::<User>::new()
                .brand("Navis e2e")
                .languages([Language::En, Language::Uk])
                .without_login_limit()
                .bell()
                .two_factor()
                .share_views(|_| true);
            // The same panel laid out the other way, on an address of its own.
            providers.add(if std::env::var("E2E_LAYOUT").is_ok_and(|layout| layout == "top") {
                panel.navigation(Navigation::Top).density(Density::Compact)
            } else {
                panel
            });
        }))
}

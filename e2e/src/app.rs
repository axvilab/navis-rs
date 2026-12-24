use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model;
use navis::{Language, Panel};

use crate::user::User;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> laravel::Result<ApplicationBuilder> {
    Ok(Application::configure()
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(
                Panel::<User>::new()
                    .brand("Navis e2e")
                    .languages([Language::En, Language::Uk])
                    .without_login_limit()
                    .bell(),
            );
        }))
}

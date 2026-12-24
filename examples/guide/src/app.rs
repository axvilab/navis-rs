use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model::{self, create};
use navis::{Language, NewUser, Panel};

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
                    .make_user(async |new: NewUser| {
                        create!(User {
                            name: new.name,
                            email: new.email,
                            password: new.password,
                        })
                        .await
                    })
                    .brand("Harbor Supplies")
                    .saved_views()
                    .share_views(|user| user.is_manager())
                    .translations(Language::En, include_str!("../lang/en.json")),
            );
        }))
}

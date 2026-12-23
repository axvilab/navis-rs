use laravel::foundation::ApplicationBuilder;
use laravel::{Application, model};

use laravel::model::create;
use navis::{NewUser, Panel};

use crate::user::User;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_providers(|providers| {
            providers.add(Panel::<User>::new().make_user(async |new: NewUser| {
                create!(User {
                    name: new.name,
                    email: new.email,
                    password: new.password,
                })
                .await
            }));
        })
}

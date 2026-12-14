//! The admin's own account: the details the profile page saves, and the page the framework's
//! verification links open.

use laravel::auth::EmailVerification;
use laravel::hash::Password;
use laravel::http::Redirect;
use laravel::model::update;
use navis::{Done, PageContext};

use crate::models::User;

/// What the profile page's details form sends.
#[laravel::input]
#[validate(authenticated)]
#[derive(navis::Fields)]
pub struct UpdateProfile {
    #[validate(required, max_length(80))]
    name: String,
    #[transform(lowercase)]
    #[validate(required, email, unique(User::email, ignore = user))]
    email: String,
    #[validate(required, current_password)]
    current_password: Password,
}

/// Saves the admin's name and email.
pub async fn update_profile(cx: PageContext<User>, input: UpdateProfile) -> navis::Result<Done> {
    let mut user = cx.user().clone();
    update!(user {
        name: input.name,
        email: input.email
    })
    .await?;
    Ok(Done::notice("Profile saved."))
}

/// The page the framework's own verification links open, which an application whose users
/// verify their email marks; the panel's links go to the panel.
#[laravel::auth::page(verify_email)]
pub async fn verify_email(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    verification.verify().await?;
    Ok(Redirect::to("/admin"))
}

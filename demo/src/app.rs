use laravel::Application;
use laravel::foundation::ApplicationBuilder;
use laravel::model::{self, create};
use laravel::time::tz::TimeZone;
use navis::{Icon, InputForm, Language, MenuItem, Navigation, NewUser, Panel};

use crate::account::{self, UpdateProfile};
use crate::admin;
use crate::invoices;
use crate::models::User;

laravel::db::migrations!(fn migrations = "database/migrations");

/// The menu in the top bar when `DEMO_NAVIGATION=top`, else in the sidebar.
fn navigation() -> Navigation {
    match std::env::var("DEMO_NAVIGATION").as_deref() {
        Ok("top") => Navigation::Top,
        _ => Navigation::Sidebar,
    }
}

/// The application, or what is wrong with its settings.
pub fn configure() -> laravel::Result<ApplicationBuilder> {
    let kyiv = TimeZone::get("Europe/Kyiv")?;
    Ok(invoices::with_worker(Application::configure())
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            // The panel's page that asks for the code of a second factor.
            auth.session::<model::Users<User>>().discover("navis");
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
                    .timezone(kyiv)
                    .remember_lists(true)
                    .bell()
                    .share_views(|user| user.is_admin)
                    .navigation(navigation())
                    .menu([MenuItem::link("Storefront", "/")
                        .icon(Icon::ShoppingCart)
                        .group(admin::SHOP)
                        .new_tab()])
                    .user_menu([
                        MenuItem::link("Guides", "https://github.com/axvilab/navis-rs/tree/main/docs")
                            .icon(Icon::BookOpen)
                            .new_tab(),
                    ])
                    .make_user(async |new: NewUser| {
                        create!(User {
                            name: new.name,
                            email: new.email,
                            password: new.password,
                            is_admin: true,
                            email_verified_at: Some(laravel::time::Timestamp::now()),
                        })
                        .await
                    })
                    .password_reset()
                    .email_verification()
                    .two_factor()
                    .profile(|user: &User| {
                        InputForm::new()
                            .run(account::update_profile)
                            .fill(user)
                            .field(UpdateProfile::name)
                            .label("Full name")
                            .field(UpdateProfile::email)
                            .field(UpdateProfile::current_password)
                            .helper("Needed to change your email.")
                    }),
            );
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/", async || "Harbor Supplies. The panel is at /admin.");
                route.get("/verify-email/{id}/{hash}", account::verify_email);
            });
        }))
}

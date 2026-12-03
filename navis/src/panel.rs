//! The panel: its settings and its service provider.

use std::marker::PhantomData;
use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::middleware::Throttle;
use laravel::view::minijinja::value::Kwargs;

use crate::i18n::I18n;
use crate::icon::{self, IconSet};
use crate::routes;
use crate::user::PanelUser;

/// How large the panel's controls are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Density {
    /// Small controls, the most rows on a screen.
    Compact,
    /// The middle size.
    #[default]
    Comfortable,
    /// Large controls with more room around them.
    Spacious,
}

impl Density {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Comfortable => "comfortable",
            Self::Spacious => "spacious",
        }
    }
}

/// What every request of the panel reads.
pub(crate) struct Settings {
    /// The panel's path, such as `/admin`.
    pub path: String,
    pub brand: String,
    pub density: Density,
    pub density_switch: bool,
    pub theme_switch: bool,
    pub i18n: Arc<I18n>,
    pub icons: Arc<IconSet>,
    pub login_attempts: u32,
}

/// The settings, shared with the panel's handlers.
#[derive(Clone)]
pub(crate) struct State(pub Arc<Settings>);

/// The admin panel for the user type `U`. Add it to the application's providers.
pub struct Panel<U> {
    path: String,
    brand: String,
    density: Density,
    density_switch: bool,
    theme_switch: bool,
    language: String,
    languages: Vec<String>,
    login_attempts: u32,
    user: PhantomData<fn() -> U>,
}

impl<U: PanelUser> Default for Panel<U> {
    fn default() -> Self {
        Self::new()
    }
}

impl<U: PanelUser> Panel<U> {
    /// A panel at `/admin`, in English, where users may switch the theme and the density.
    #[must_use]
    pub fn new() -> Self {
        Self {
            path: "/admin".into(),
            brand: "Navis".into(),
            density: Density::default(),
            density_switch: true,
            theme_switch: true,
            language: "en".into(),
            languages: Vec::new(),
            login_attempts: 5,
            user: PhantomData,
        }
    }

    /// The path the panel lives under. `/admin` by default.
    #[must_use]
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.path = format!("/{}", path.into().trim_matches('/'));
        self
    }

    /// The name shown in the sidebar, on the sign-in page and in page titles.
    #[must_use]
    pub fn brand(mut self, name: impl Into<String>) -> Self {
        self.brand = name.into();
        self
    }

    /// The size of the controls until a user picks their own.
    #[must_use]
    pub fn density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    /// Whether users may pick the density in their menu. On by default.
    #[must_use]
    pub fn density_switch(mut self, on: bool) -> Self {
        self.density_switch = on;
        self
    }

    /// Whether users may pick the light or dark theme in their menu. On by default.
    #[must_use]
    pub fn theme_switch(mut self, on: bool) -> Self {
        self.theme_switch = on;
        self
    }

    /// The panel's languages: the first is the default, and users may switch between them in their
    /// menu. English and Ukrainian are built in.
    #[must_use]
    pub fn languages<I, S>(mut self, codes: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut codes: Vec<String> = codes.into_iter().map(Into::into).collect();
        if !codes.is_empty() {
            self.language = codes.remove(0);
            self.languages = codes;
        }
        self
    }

    /// How many sign-in attempts one address may make a minute. 5 by default.
    #[must_use]
    pub fn login_attempts(mut self, per_minute: u32) -> Self {
        self.login_attempts = per_minute;
        self
    }
}

impl<U: PanelUser> ServiceProvider for Panel<U> {
    fn config(&self, _config: &mut Config, _env: &Env) {}

    fn register(&self, app: &mut Registrar) {
        let i18n = I18n::new(&self.language, &self.languages, &[]).unwrap_or_else(|error| panic!("Navis: {error}"));
        let icons = IconSet::new(&[]).unwrap_or_else(|error| panic!("Navis: {error}"));
        let settings = Arc::new(Settings {
            path: self.path.clone(),
            brand: self.brand.clone(),
            density: self.density,
            density_switch: self.density_switch,
            theme_switch: self.theme_switch,
            i18n: Arc::new(i18n),
            icons: Arc::new(icons),
            login_attempts: self.login_attempts,
        });

        app.views().namespace("navis", laravel::embed!("resources/views"));
        app.routing().assets("navis", laravel::embed!("public"));
        let (icons, translations, texts) = (settings.icons.clone(), settings.i18n.clone(), settings.i18n.clone());
        app.views().minijinja(move |environment| {
            let icons = icons.clone();
            environment.add_function("svg_icon", move |kwargs: Kwargs| icon::icon_function(&icons, &kwargs));
            let translations = translations.clone();
            environment.add_function("t", move |kwargs: Kwargs| {
                crate::i18n::translate_function(&translations, &kwargs)
            });
            let texts = texts.clone();
            environment.add_function("label_text", move |kwargs: Kwargs| {
                crate::i18n::text_function(&texts, &kwargs)
            });
        });
        app.instance(State(settings.clone()));

        let path = settings.path.clone();
        let attempts = settings.login_attempts;
        app.routing().web(move |route| {
            route.prefix(&path).group(|route| {
                route.get("/login", routes::show_login::<U>);
                route
                    .post("/login", routes::login::<U>)
                    .middleware(Throttle::per_minute(attempts).bucket("navis-login"));
                route.post("/logout", routes::logout::<U>);
                route.post("/language", routes::language);
                route.get("/", routes::dashboard::<U>);
            });
        });
    }
}

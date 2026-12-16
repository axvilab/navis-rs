//! Plugins: crates that add resources, pages and menu entries to a panel of any type of user.

use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::embed::Embedded;
use laravel::foundation::ServiceProvider;

use crate::any_record::AddedRecordPage;
use crate::page::PageRegistration;
use crate::resource::{Adjusted, Registration};
use crate::{Adjust, Language, MenuItem, PanelPage, PanelResource, PanelUser, RecordPage, Records};

/// What [`Panel::plugin`](crate::Panel::plugin) takes: a service provider that also adds to the
/// panel of users of type `U`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a plugin for a panel whose users are `{U}`",
    label = "not a plugin of this panel"
)]
pub trait Plugin<U: PanelUser>: ServiceProvider {
    /// Its name, as its crate's: letters, digits and dashes. Its templates are named with it,
    /// `navis-activity::timeline`, and its files are served under it. A panel takes one plugin of
    /// a name.
    const NAME: &'static str;

    /// What the plugin adds to the panel.
    fn extend(&self, panel: Extension<U>) -> Extension<U>;
}

/// What a plugin adds, in the words of the panel.
#[must_use]
pub struct Extension<U> {
    name: &'static str,
    pub(crate) added: Added,
    user: PhantomData<fn() -> U>,
}

#[derive(Default)]
pub(crate) struct Added {
    pub resources: Vec<(&'static str, Registration)>,
    pub pages: Vec<&'static PageRegistration>,
    pub record_pages: Vec<AddedRecordPage>,
    pub menu: Vec<crate::menu::Item>,
    pub translations: Vec<(Language, String)>,
    pub adjusted: Vec<Adjusted>,
    pub templates: Vec<(&'static str, Embedded)>,
    pub assets: Vec<(&'static str, Embedded)>,
}

impl<U: PanelUser> Extension<U> {
    pub(crate) fn new(name: &'static str) -> Self {
        Self {
            name,
            added: Added::default(),
            user: PhantomData,
        }
    }

    /// Adds a resource.
    pub fn resource<R: PanelResource<U>>(mut self) -> Self {
        self.added.resources.push((self.name, Registration::of::<R>()));
        self
    }

    /// Changes a resource by the plugin's settings, which its own functions, having no `self`,
    /// don't see. The application's changes come after these.
    ///
    /// ```ignore
    /// panel
    ///     .resource::<Activities<U>>()
    ///     .adjust::<Activities<U>>(|log| log.table(move |table| table.per_page(rows)))
    /// ```
    pub fn adjust<R: PanelResource<U>>(mut self, adjust: impl FnOnce(Adjust<R, U>) -> Adjust<R, U>) -> Self {
        self.added.adjusted.push(Adjusted::of(adjust));
        self
    }

    /// Adds a page, named by its function.
    pub fn page<P: PanelPage<U>>(mut self) -> Self {
        self.added.pages.push(P::REGISTRATION);
        self
    }

    /// Adds a page to the records of `on`, whatever their models: a tab beside the record's own
    /// page. It takes an [`AnyRecord`](crate::AnyRecord).
    ///
    /// ```ignore
    /// panel.record_page::<history>(Records::every())
    /// ```
    ///
    /// The panel stops at start when it doesn't have a resource of `on`, or one of them has a page
    /// at this address already.
    pub fn record_page<P: RecordPage<U>>(mut self, on: Records) -> Self {
        self.added.record_pages.push(AddedRecordPage {
            plugin: self.name,
            page: P::REGISTRATION,
            on,
        });
        self
    }

    /// Adds entries to the menu.
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem<U>>) -> Self {
        self.added.menu.extend(items.into_iter().map(MenuItem::erased));
        self
    }

    /// Adds the plugin's words in a language; the application's own win over them.
    pub fn translations(mut self, language: Language, source: impl Into<String>) -> Self {
        self.added.translations.push((language, source.into()));
        self
    }

    /// Adds the plugin's templates, named after it: `timeline.html` is
    /// `navis-activity::timeline`. The application's own in
    /// `resources/views/vendor/navis-activity` win over them.
    ///
    /// ```ignore
    /// panel
    ///     .templates(laravel::embed!("resources/views"))
    ///     .assets(laravel::embed!("public"))
    /// ```
    pub fn templates(mut self, files: Embedded) -> Self {
        self.added.templates.push((self.name, files));
        self
    }

    /// Adds the plugin's stylesheets, scripts and other files, served at
    /// `/vendor/navis-activity/..`. They are in the binary, and a block that needs one says so:
    /// [`Template::script`](crate::block::Template::script). The application's own in
    /// `public/vendor/navis-activity` win over them.
    pub fn assets(mut self, files: Embedded) -> Self {
        self.added.assets.push((self.name, files));
        self
    }
}

/// Whether `name` can be a plugin's: letters, digits and dashes, and not the panel's own.
pub(crate) const fn can_name(name: &str) -> bool {
    let name = name.as_bytes();
    let mut at = 0;
    while at < name.len() {
        if !(name[at].is_ascii_alphanumeric() || name[at] == b'-') {
            return false;
        }
        at += 1;
    }
    !matches!(name, b"" | b"navis" | b"navis-script")
}

/// A plugin as the provider it is, whatever its type.
pub(crate) trait AnyPlugin: Send + Sync {
    fn config(&self, config: &mut Config, env: &Env);
    fn register(&self, app: &mut Registrar);
    fn boot<'a>(&'a self, app: &'a Container) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>>;
}

impl<P: ServiceProvider> AnyPlugin for P {
    fn config(&self, config: &mut Config, env: &Env) {
        ServiceProvider::config(self, config, env);
    }

    fn register(&self, app: &mut Registrar) {
        ServiceProvider::register(self, app);
    }

    fn boot<'a>(&'a self, app: &'a Container) -> Pin<Box<dyn Future<Output = laravel::Result<()>> + Send + 'a>> {
        Box::pin(ServiceProvider::boot(self, app))
    }
}

#[cfg(test)]
mod tests {
    use super::can_name;

    #[test]
    fn a_name_is_plain_and_not_the_panels_own() {
        assert!(can_name("navis-activity") && can_name("log2"));
        for wrong in ["", "navis", "navis-script", "a/b", "a::b", "a b", "a.b"] {
            assert!(!can_name(wrong), "{wrong}");
        }
    }
}

//! Plugins: crates that add resources, pages and menu entries to a panel of any type of user.

use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;

use crate::page::PageRegistration;
use crate::resource::{Adjusted, Registration};
use crate::{Adjust, Language, MenuItem, PanelPage, PanelResource, PanelUser};

/// What [`Panel::plugin`](crate::Panel::plugin) takes: a service provider that also adds to the
/// panel of users of type `U`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't a plugin for a panel whose users are `{U}`",
    label = "not a plugin of this panel"
)]
pub trait Plugin<U: PanelUser>: ServiceProvider {
    /// What the plugin adds to the panel.
    fn extend(&self, panel: Extension<U>) -> Extension<U>;
}

/// What a plugin adds, in the words of the panel.
#[must_use]
pub struct Extension<U> {
    pub(crate) added: Added,
    user: PhantomData<fn() -> U>,
}

#[derive(Default)]
pub(crate) struct Added {
    pub resources: Vec<Registration>,
    pub pages: Vec<&'static PageRegistration>,
    pub menu: Vec<crate::menu::Item>,
    pub translations: Vec<(Language, String)>,
    pub adjusted: Vec<Adjusted>,
}

impl<U: PanelUser> Extension<U> {
    pub(crate) fn new() -> Self {
        Self {
            added: Added::default(),
            user: PhantomData,
        }
    }

    /// Adds a resource.
    pub fn resource<R: PanelResource<U>>(mut self) -> Self {
        self.added.resources.push(Registration::of::<R>());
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

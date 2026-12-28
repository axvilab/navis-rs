//! The panel: its settings and its service provider.

use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::sync::Arc;
use std::time::Duration;

use laravel::config::session::Driver;
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use laravel::http::middleware::{LimitUploads, Throttle};
use laravel::time::Weekday;
use laravel::time::tz::TimeZone;
use laravel::view::minijinja::value::{Kwargs, Rest, Value};
use laravel::view::minijinja::{Error, ErrorKind, State as JinjaState};

use crate::Language;
use crate::csp::{self, Csp, Policy};
use crate::form::Columns;
use crate::i18n::I18n;
use crate::icon;
use crate::menu::{InUserMenu, MenuItem};
use crate::resource::{self, AnyResource};
use crate::routes;
use crate::user::PanelUser;

/// Where notices pop up on the screen.
///
/// ```ignore
/// Panel::<User>::new().notice_position(NoticePosition::BottomCenter)
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum NoticePosition {
    /// The top corner on the start side.
    TopStart,
    /// The top, in the middle.
    TopCenter,
    /// The top corner on the end side: on the right, in a language written left to right.
    #[default]
    TopEnd,
    /// The bottom corner on the start side.
    BottomStart,
    /// The bottom, in the middle.
    BottomCenter,
    /// The bottom corner on the end side.
    BottomEnd,
}

impl NoticePosition {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::TopStart => "top-start",
            Self::TopCenter => "top-center",
            Self::TopEnd => "top-end",
            Self::BottomStart => "bottom-start",
            Self::BottomCenter => "bottom-center",
            Self::BottomEnd => "bottom-end",
        }
    }
}

/// Where the panel's menu is: a sidebar, or a row in the top bar.
///
/// ```ignore
/// Panel::<User>::new().navigation(Navigation::Top)
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Navigation {
    /// A sidebar on the side, which the user may fold.
    #[default]
    Sidebar,
    /// A row in the top bar, each menu group a drop-down. A narrow window keeps the sidebar,
    /// as a drawer.
    Top,
}

/// How large the panel's controls are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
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

    /// The density `as_str` names, else `None`.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        [Self::Compact, Self::Comfortable, Self::Spacious]
            .into_iter()
            .find(|density| density.as_str() == name)
    }
}

/// The mark the panel shows until the application sets its own: a sailing ship on the brand
/// colour, since Navis is Latin for "ship".
pub(crate) const DEFAULT_MARK: &str = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'><rect width='32' height='32' rx='8' fill='#d9301a'/><g fill='none' stroke='#fff' stroke-width='2.2' stroke-linecap='round' stroke-linejoin='round'><path d='M16.5 6v15'/><path d='M16.5 7c5.2 2.6 7.5 7 7.5 14h-7.5'/><path d='M13.5 11.5c-2.9 2.2-4.6 5.4-5 9.5h5'/><path d='M6 24.5c3.3 2.3 16.7 2.3 20 0'/></g></svg>";

/// What the application says of a user of its panel's type.
pub(crate) type UserCheck = Arc<dyn Fn(&dyn std::any::Any) -> bool + Send + Sync>;

/// What every request of the panel reads.
pub(crate) struct Settings {
    /// The panel's path, such as `/admin`, or empty for a panel at the root of its host. Build
    /// addresses with [`Settings::url`].
    pub path: String,
    pub brand: String,
    /// The brand's mark, as SVG markup.
    pub mark: String,
    pub density: Density,
    pub navigation: Navigation,
    /// Where notices pop up, when the panel says.
    pub notice_position: Option<NoticePosition>,
    pub notices_close_after: std::time::Duration,
    pub density_switch: bool,
    pub theme_switch: bool,
    pub i18n: Arc<I18n>,
    /// Sign-in attempts one address may make a minute; `None` for no limit.
    pub login_attempts: Option<u32>,
    /// What the sign-in page says above its form.
    pub login_note: Option<String>,
    /// Whether the sign-in page offers "Forgot your password?".
    pub password_reset: bool,
    /// How users verify their email address, when the panel asks them to.
    pub verification: Option<crate::auth::Verification>,
    /// The users' second factor, when the panel asks for it on a page of its own.
    pub second_factor: Option<crate::two_factor::SecondFactor>,
    /// The profile page, unless the panel has none, and the application's form of the user's
    /// details on it.
    pub profile: Option<&'static crate::page::PageRegistration>,
    pub profile_details: Option<crate::auth::DetailsForm>,
    /// The zone whose clocks times are shown by.
    pub timezone: TimeZone,
    /// How long typing pauses before an input that searches as the user types sends it.
    pub debounce: Duration,
    /// How many of a filter's values its chip names before "+N".
    pub chip_values: usize,
    /// The top bar has the bell with the notices kept for the user.
    pub bell: bool,
    /// Users save views of the lists.
    pub saved_views: bool,
    /// Which users share theirs with everyone.
    pub share_views: Option<UserCheck>,
    /// The day the calendar's weeks start on, whatever the language says.
    pub first_day: Option<Weekday>,
    /// How many columns a form lays its fields out in, unless it says.
    pub form_columns: Columns,
    /// How a record's page shows several related lists, unless its resource says.
    pub related_layout: crate::relation::RelatedLayout,
    /// Where a table's row actions show, and how they look, unless the table says.
    pub row_actions: Option<crate::table::RowActions>,
    pub action_content: crate::look::ButtonContent,
    /// The page sizes a table offers and starts with, and whether its pages link to the
    /// first and the last, unless the table says.
    pub page_sizes: Vec<crate::table::PageSize>,
    pub per_page: u64,
    pub extreme_page_links: bool,
    /// Whether a list opens as its user left it, unless the table says; `None` where none can, as
    /// the session is kept in a cookie.
    pub remember_lists: Option<bool>,
    /// Whether a click beside a dialog closes it, and whether leaving a form with changes asks
    /// first, unless a form says.
    pub close_on_click_away: bool,
    pub warn_unsaved: bool,
    /// Whether forms check their fields as they are filled in, unless one says.
    pub precognitive: bool,
    /// Where a form goes once saved, unless it says.
    pub after_create: crate::form::AfterSave,
    pub after_update: crate::form::AfterSave,
    /// Whether forms for a new record offer "Create & create another", unless one says no.
    pub create_another: bool,
    /// Where a record's own page opens, unless its resource says.
    pub view_in: crate::form::Place,
    /// How a record's own page shows its values, unless its resource says.
    pub view_style: crate::record_view::ViewStyle,
    /// What a record's own page does with empty values, unless its resource or a value says.
    pub view_empty: crate::record_view::Empty,
    /// Whether pickers create and change related records, unless a form or a field says.
    pub pickers: crate::form::PickerDefaults,
    /// The theme's CSS, empty for Navis's own look, and the application's stylesheets.
    pub theme_css: String,
    /// The theme's frame is a light one: what stands on it is dark.
    pub light_frame: bool,
    pub stylesheets: Vec<String>,
    /// The theme a user sees until they pick one.
    pub default_mode: crate::theme::Mode,
    /// The logo's image, its dark version and its height, in place of the mark and the name.
    pub logo: Option<(String, Option<String>, String)>,
    /// The tab's icon, in place of the mark.
    pub favicon: Option<String>,
    /// The application's resources, by the part of the address that names them.
    pub resources: BTreeMap<String, Arc<dyn AnyResource>>,
    /// The tables of the application's `TableData`, by the data's name.
    pub data_tables: BTreeMap<String, Arc<dyn crate::table::list::AnyData>>,
    /// The application's own pages, by their address.
    pub pages: BTreeMap<String, &'static crate::page::PageRegistration>,
    /// The application's own page at the panel's address; the panel's greeting without one.
    pub dashboard: Option<&'static crate::page::PageRegistration>,
    /// The application's own entries of the menu and of the user menu.
    pub menu: Vec<Arc<crate::menu::Item>>,
    pub user_menu: Vec<Arc<crate::menu::Item>>,
    /// What the panel's search asks besides the resources, or `None` for a panel without it.
    pub search: Option<Vec<crate::search::Source>>,
    /// The resources' own pages, by the resource's address and the page's.
    pub resource_pages: crate::page::ResourcePages,
    /// The name of the panel's type of user, which a page written by `navis:page` takes.
    pub user_type: &'static str,
    /// Which tables' unique columns, which title records, have been read from the database.
    pub titles: crate::title::Learning,
}

impl Settings {
    /// The address of `rest`, a path that starts with `/`, in the panel: `/admin/products`, or
    /// `/products` for a panel at the root.
    pub(crate) fn url(&self, rest: &str) -> String {
        format!("{}{rest}", self.path)
    }

    /// The path the panel's cookies are sent under: the panel's, or `/` at the root.
    pub(crate) fn cookie_path(&self) -> &str {
        if self.path.is_empty() { "/" } else { &self.path }
    }
}

/// The settings, shared with the panel's handlers.
#[derive(Clone)]
pub(crate) struct State(pub Arc<Settings>);

/// The admin panel for the user type `U`. Add it to the application's providers.
pub struct Panel<U> {
    path: String,
    brand: String,
    mark: String,
    density: Density,
    navigation: Navigation,
    menu: Vec<crate::menu::Item>,
    user_menu: Vec<crate::menu::Item>,
    search: bool,
    search_sources: Vec<crate::search::Source>,
    notice_position: Option<NoticePosition>,
    notices_close_after: std::time::Duration,
    density_switch: bool,
    theme_switch: bool,
    languages: Vec<Language>,
    translations: Vec<(Language, String)>,
    login_attempts: Option<u32>,
    login_note: Option<String>,
    password_reset: bool,
    verification: Option<crate::auth::Verification>,
    second_factor: Option<crate::two_factor::SecondFactor>,
    profile: bool,
    profile_details: Option<crate::auth::DetailsForm>,
    timezone: TimeZone,
    debounce: Duration,
    chip_values: usize,
    bell: bool,
    saved_views: bool,
    share_views: Option<UserCheck>,
    first_day: Option<Weekday>,
    form_columns: Columns,
    related_layout: crate::relation::RelatedLayout,
    row_actions: Option<crate::table::RowActions>,
    action_content: crate::look::ButtonContent,
    page_sizes: Vec<crate::table::PageSize>,
    per_page: crate::table::PageSize,
    extreme_page_links: bool,
    remember_lists: bool,
    close_on_click_away: bool,
    warn_unsaved: bool,
    precognitive: bool,
    after_create: crate::form::AfterSave,
    after_update: crate::form::AfterSave,
    create_another: bool,
    view_in: crate::form::Place,
    view_style: crate::record_view::ViewStyle,
    view_empty: crate::record_view::Empty,
    pickers: crate::form::PickerDefaults,
    require_policies: bool,
    csp: Csp,
    theme: crate::theme::Theme,
    logo: Option<crate::theme::Logo>,
    favicon: Option<String>,
    make_user: Option<crate::commands::UserMaker>,
    plugins: Vec<(&'static str, Arc<dyn crate::plugin::AnyPlugin>)>,
    added: crate::plugin::Added,
    adjusted: Vec<resource::Adjusted>,
    user: PhantomData<fn() -> U>,
}

impl<U: PanelUser> Default for Panel<U> {
    fn default() -> Self {
        Self::new()
    }
}

impl<U: PanelUser> Panel<U> {
    conditional!();

    /// Adds a plugin: what it [extends](crate::Plugin::extend) the panel with, and what it
    /// registers as the service provider it is.
    ///
    /// # Panics
    ///
    /// At start, when two plugins have one [`NAME`](crate::Plugin::NAME).
    #[must_use]
    pub fn plugin<P: crate::Plugin<U>>(mut self, plugin: P) -> Self {
        const {
            assert!(
                crate::plugin::can_name(P::NAME),
                "a plugin's `NAME` is its crate's name: letters, digits and dashes, such as `navis-activity`, and not `navis`"
            );
        }
        let added = plugin.extend(crate::Extension::new(P::NAME)).added;
        self.menu.extend(added.menu);
        self.added.resources.extend(added.resources);
        self.added.pages.extend(added.pages);
        self.added.record_pages.extend(added.record_pages);
        self.added.translations.extend(added.translations);
        self.added.adjusted.extend(added.adjusted);
        self.added.templates.extend(added.templates);
        self.added.assets.extend(added.assets);
        self.plugins.push((P::NAME, Arc::new(plugin)));
        self
    }

    /// Changes a resource a plugin brings: what it is called, its table and form, and who may do
    /// what. Over the resource's own definition come the plugin's changes, then these, whatever
    /// order the panel names them in.
    ///
    /// ```ignore
    /// Panel::<User>::new()
    ///     .plugin(ActivityLog::new())
    ///     .adjust::<Activities<User>>(|log| {
    ///         log.plural_label("Audit")
    ///             .allowed(audit)
    ///             .table(|table| table.column(Activity::by))
    ///     })
    /// ```
    ///
    /// # Panics
    ///
    /// At start, when the panel doesn't have the resource: its plugin isn't added.
    #[must_use]
    pub fn adjust<R: crate::PanelResource<U>>(
        mut self,
        adjust: impl FnOnce(crate::Adjust<R, U>) -> crate::Adjust<R, U>,
    ) -> Self {
        self.adjusted.push(resource::Adjusted::of(adjust));
        self
    }

    /// A panel at `/admin`, in English, where users may switch the theme and the density.
    #[must_use]
    pub fn new() -> Self {
        Self {
            path: "/admin".into(),
            brand: "Navis".into(),
            mark: DEFAULT_MARK.into(),
            density: Density::default(),
            navigation: Navigation::default(),
            menu: Vec::new(),
            user_menu: Vec::new(),
            search: true,
            search_sources: Vec::new(),
            notice_position: None,
            notices_close_after: std::time::Duration::from_secs(6),
            density_switch: true,
            theme_switch: true,
            languages: Vec::new(),
            translations: Vec::new(),
            login_attempts: Some(5),
            login_note: None,
            password_reset: false,
            verification: None,
            second_factor: None,
            profile: true,
            profile_details: None,
            timezone: TimeZone::UTC,
            debounce: Duration::from_millis(500),
            chip_values: 2,
            bell: false,
            saved_views: false,
            share_views: None,
            first_day: None,
            form_columns: Columns::Two,
            related_layout: crate::relation::RelatedLayout::Tabs,
            row_actions: None,
            action_content: crate::look::ButtonContent::Icon,
            page_sizes: [10, 25, 50, 100].map(crate::table::PageSize::Rows).to_vec(),
            per_page: crate::table::PageSize::Rows(25),
            extreme_page_links: false,
            remember_lists: false,
            close_on_click_away: true,
            warn_unsaved: true,
            precognitive: false,
            after_create: crate::form::AfterSave::Back,
            after_update: crate::form::AfterSave::Back,
            create_another: true,
            view_in: crate::form::Place::Page,
            view_style: crate::record_view::ViewStyle::Details,
            view_empty: crate::record_view::Empty::Placeholder,
            pickers: crate::form::PickerDefaults::default(),
            require_policies: false,
            csp: Csp::new(),
            theme: crate::theme::Theme::new(),
            logo: None,
            favicon: None,
            make_user: None,
            plugins: Vec::new(),
            added: crate::plugin::Added::default(),
            adjusted: Vec::new(),
            user: PhantomData,
        }
    }

    /// The path the panel lives under. `/admin` by default; `/` puts the panel at the root of
    /// its host, such as an admin on a subdomain of its own, where every address the
    /// application doesn't route itself, and that is no file of `public/` or a package's asset,
    /// is the panel's 404.
    #[must_use]
    pub fn path(mut self, path: impl Into<String>) -> Self {
        let path = path.into();
        let path = path.trim_matches('/');
        self.path = if path.is_empty() {
            String::new()
        } else {
            format!("/{path}")
        };
        self
    }

    /// The name shown in the sidebar, on the sign-in page and in page titles.
    #[must_use]
    pub fn brand(mut self, name: impl Into<String>) -> Self {
        self.brand = name.into();
        self
    }

    /// The brand's mark as SVG markup you trust: shown beside the name, alone when the sidebar is
    /// folded, and as the browser tab's icon. A sailing ship by default.
    #[must_use]
    pub fn mark(mut self, svg: impl Into<String>) -> Self {
        self.mark = svg.into();
        self
    }

    /// The size of the controls until a user picks their own.
    #[must_use]
    pub fn density(mut self, density: Density) -> Self {
        self.density = density;
        self
    }

    /// Where the panel's menu is: a sidebar (the default) or a row in the top bar.
    ///
    /// ```ignore
    /// use navis::Navigation;
    ///
    /// Panel::<User>::new().navigation(Navigation::Top)
    /// ```
    #[must_use]
    pub fn navigation(mut self, navigation: Navigation) -> Self {
        self.navigation = navigation;
        self
    }

    /// Entries of the application's own in the menu, beside the resources and the pages; a second
    /// call adds more.
    ///
    /// ```ignore
    /// Panel::<User>::new().menu([
    ///     MenuItem::link("Shop", "https://shop.example.com").icon(Icon::Store).new_tab(),
    ///     MenuItem::link("Queue", "/horizon").group(SYSTEM).sort(9),
    /// ])
    /// ```
    #[must_use]
    pub fn menu(mut self, items: impl IntoIterator<Item = MenuItem<U>>) -> Self {
        self.menu.extend(items.into_iter().map(MenuItem::erased));
        self
    }

    /// Entries of the application's own in the user menu, above "Sign out", in the order written;
    /// a second call adds more. They take no `group`, `sort` or `badge_using`.
    #[must_use]
    pub fn user_menu(mut self, items: impl IntoIterator<Item = MenuItem<U, InUserMenu>>) -> Self {
        self.user_menu.extend(items.into_iter().map(MenuItem::erased));
        self
    }

    /// Results of the panel's search that aren't records of a resource, such as the pages of the
    /// application's documentation, from a handler; a second call adds another.
    ///
    /// ```ignore
    /// Panel::<User>::new().search_using(async |term: SearchTerm, docs: Inject<Docs>| {
    ///     Ok(docs.find(&term).await?.into_iter()
    ///         .map(|page| SearchResult::new(page.title, page.url).icon(Icon::BookOpen).group("Help"))
    ///         .collect())
    /// })
    /// ```
    ///
    /// Its arguments are extractors: [`SearchTerm`](crate::SearchTerm) is what was typed,
    /// `PageContext<User>` says who searches. Give only what that user may see. The handlers run
    /// one after another each time typing pauses; the first ten results of each are shown.
    ///
    /// # Panics
    ///
    /// At start, when a context names another type of user than the panel's.
    #[must_use]
    pub fn search_using<F: crate::search::SearchHandler<Args>, Args>(mut self, handler: F) -> Self {
        self.search_sources.push(crate::search::Source::of(handler));
        self
    }

    /// No search over the whole panel: no box in the top bar and no page of results. Tables keep
    /// their own search. To leave out one resource, set its
    /// [`IN_SEARCH`](crate::Resource::IN_SEARCH).
    #[must_use]
    pub fn without_search(mut self) -> Self {
        self.search = false;
        self
    }

    /// A bell in the top bar, with the notices kept for the user by
    /// [`Notice::keep_for`](crate::Notice::keep_for): how many they haven't read, the latest ones, and
    /// a page of all of them. The number is new on every page, and every 30 seconds while one is
    /// open.
    ///
    /// ```ignore
    /// Panel::<User>::new().bell()
    /// ```
    ///
    /// The notices are in a table made by a migration that holds
    /// [`navis::notices_table!();`](crate::notices_table).
    #[must_use]
    pub const fn bell(mut self) -> Self {
        self.bell = true;
        self
    }

    /// Users save views of the lists: a list with its tab, search, filters, order, groups, page size
    /// and columns under a name of theirs, opened again with one click. Each sees their own.
    ///
    /// ```ignore
    /// Panel::<User>::new().saved_views()
    /// ```
    ///
    /// The views are in a table made by a migration that holds
    /// [`navis::views_table!();`](crate::views_table).
    /// [`Table::without_saved_views`](crate::Table::without_saved_views) leaves out one list.
    #[must_use]
    pub const fn saved_views(mut self) -> Self {
        self.saved_views = true;
        self
    }

    /// [Saved views](Self::saved_views) that the users `may` says yes of can share: everyone who sees
    /// the list then opens them from its menu, with what they are allowed to see. A shared view is
    /// changed and deleted by its user, and by those who may share.
    ///
    /// ```ignore
    /// Panel::<User>::new().share_views(|user| user.is_admin)
    /// ```
    #[must_use]
    pub fn share_views(mut self, may: impl Fn(&U) -> bool + Send + Sync + 'static) -> Self {
        self.saved_views = true;
        self.share_views = Some(Arc::new(move |user| user.downcast_ref().is_some_and(&may)));
        self
    }

    /// Where notices pop up: by default in the top corner at the end, over the top bar, and at
    /// the foot of a window narrower than 80rem (a tablet, a phone). A position given here holds in every window.
    ///
    /// ```ignore
    /// Panel::<User>::new().notice_position(NoticePosition::BottomCenter)
    /// ```
    #[must_use]
    pub fn notice_position(mut self, position: NoticePosition) -> Self {
        self.notice_position = Some(position);
        self
    }

    /// How long good news stays before it closes by itself, unless a notice says; six seconds by
    /// default. Warnings and errors stay until they are closed.
    #[must_use]
    pub fn notices_close_after(mut self, after: std::time::Duration) -> Self {
        self.notices_close_after = after;
        self
    }

    /// Users may not pick the density in their menu; they may by default.
    #[must_use]
    pub fn without_density_switch(mut self) -> Self {
        self.density_switch = false;
        self
    }

    /// Users may not pick the light or dark theme in their menu; they may by default.
    #[must_use]
    pub fn without_theme_switch(mut self) -> Self {
        self.theme_switch = false;
        self
    }

    /// The panel's languages: the first is the default, and users may switch between them in their
    /// menu. English only by default.
    ///
    /// ```ignore
    /// Panel::<User>::new().languages([Language::Uk, Language::En, Language::De])
    /// ```
    ///
    /// Every [`Language`] but [`Language::custom`] has the panel's texts built in; an
    /// application's own language needs them from [`Panel::translations`].
    ///
    /// # Panics
    ///
    /// At start, when a language is listed twice or an application's own has no translations.
    #[must_use]
    pub fn languages(mut self, languages: impl IntoIterator<Item = Language>) -> Self {
        self.languages = languages.into_iter().collect();
        self
    }

    /// The zone whose clocks times are shown and typed by. The application keeps its times in
    /// UTC; this only changes how the panel shows and reads them. UTC by default.
    ///
    /// ```ignore
    /// use laravel::time::tz::TimeZone;
    ///
    /// Panel::<User>::new().timezone(TimeZone::get("Europe/Kyiv")?)
    /// ```
    #[must_use]
    pub fn timezone(mut self, zone: TimeZone) -> Self {
        self.timezone = zone;
        self
    }

    /// How long typing pauses before an input that works as the user types sends what they
    /// typed: the panel's search, a table's search box and the boxes of its filters. 500 ms by default;
    /// `Duration::ZERO` sends on every key. A table's search and a single filter may set their
    /// own, which wins:
    ///
    /// ```ignore
    /// use std::time::Duration;
    ///
    /// Panel::<User>::new().debounce(Duration::from_millis(400)) // every table
    /// table.search_debounce(Duration::from_millis(800))         // this table's search
    /// table.filter(Product::name).debounce(Duration::ZERO)      // this filter
    /// ```
    #[must_use]
    pub fn debounce(mut self, pause: Duration) -> Self {
        self.debounce = pause;
        self
    }

    /// How many of the values a filter is set to its chip names, two by default; the others are
    /// counted ("Olena Koval, Marta Koval +3") and named in the chip's tooltip and form. `0`
    /// only counts them ("Author +5"). A table may say otherwise:
    /// [`Table::chip_values`](crate::Table::chip_values).
    #[must_use]
    pub fn chip_values(mut self, count: usize) -> Self {
        self.chip_values = count;
        self
    }

    /// The day the calendar's weeks start on. Without it each language starts them where its
    /// people do: Monday in Ukrainian and German, Sunday in American English and Japanese.
    ///
    /// ```ignore
    /// use laravel::time::Weekday;
    ///
    /// Panel::<User>::new().first_day(Weekday::Monday)
    /// ```
    #[must_use]
    pub fn first_day(mut self, day: Weekday) -> Self {
        self.first_day = Some(day);
        self
    }

    /// How many columns forms lay their fields out in: two by default. A form, a section and a
    /// field may say otherwise (see [`Form::columns`](crate::Form::columns)); on a narrow window
    /// every form is one column.
    ///
    /// ```ignore
    /// Panel::<User>::new().form_columns(Columns::Three)
    /// ```
    #[must_use]
    pub fn form_columns(mut self, columns: Columns) -> Self {
        self.form_columns = columns;
        self
    }

    /// How a record's page shows its related lists when it has more than one: as tabs by
    /// default, or one after another. A resource may say otherwise
    /// ([`Relations::layout`](crate::Relations::layout)).
    ///
    /// ```ignore
    /// Panel::<User>::new().related_layout(RelatedLayout::Stacked)
    /// ```
    #[must_use]
    pub fn related_layout(mut self, layout: crate::relation::RelatedLayout) -> Self {
        self.related_layout = layout;
        self
    }

    /// Where every table's row actions show, unless a table says:
    /// [`Table::row_actions`](crate::Table::row_actions).
    ///
    /// ```ignore
    /// Panel::<User>::new().row_actions(RowActions::FirstInline(2))
    /// ```
    #[must_use]
    pub const fn row_actions(mut self, placement: crate::table::RowActions) -> Self {
        self.row_actions = Some(placement);
        self
    }

    /// The page sizes every table offers, unless a table says: 10, 25, 50 and 100 by default.
    ///
    /// ```ignore
    /// Panel::<User>::new().page_sizes([PageSize::Rows(20), PageSize::Rows(50), PageSize::All]).per_page(PageSize::Rows(20))
    /// ```
    ///
    /// # Panics
    ///
    /// At start, when there are none, one holds no rows or more than "All", or
    /// [`per_page`](Self::per_page) isn't one of them.
    #[must_use]
    pub fn page_sizes(mut self, sizes: impl IntoIterator<Item = crate::table::PageSize>) -> Self {
        self.page_sizes = sizes.into_iter().collect();
        self
    }

    /// How many rows a table's page shows to begin with, unless the table says:
    /// `PageSize::Rows(25)` by default. It is one of the [`page_sizes`](Self::page_sizes).
    #[must_use]
    pub fn per_page(mut self, size: crate::table::PageSize) -> Self {
        self.per_page = size;
        self
    }

    /// Whether tables' pages link to the first and the last page beside previous and next,
    /// unless a table says: off by default.
    #[must_use]
    pub fn extreme_page_links(mut self, shown: bool) -> Self {
        self.extreme_page_links = shown;
        self
    }

    /// Whether every list opens as its user left it, with the tab, the search, the filters, the
    /// sort and the page size they last had, unless a table says ([`Table::remember`]): off by
    /// default.
    ///
    /// ```ignore
    /// Panel::<User>::new().remember_lists(true)
    /// ```
    ///
    /// It needs a session kept on the server: with the `cookie` session driver lists open as they do
    /// by themselves, and the start says so in the log.
    ///
    /// [`Table::remember`]: crate::Table::remember
    #[must_use]
    pub fn remember_lists(mut self, on: bool) -> Self {
        self.remember_lists = on;
        self
    }

    /// How every table's row action buttons look, unless a table says: the icon alone by
    /// default, or `ButtonContent::IconAndLabel` or `ButtonContent::Label`.
    #[must_use]
    pub const fn row_action_content(mut self, content: crate::look::ButtonContent) -> Self {
        self.action_content = content;
        self
    }

    /// Whether a click on the dimmed page beside a dialog or a drawer closes it, as Escape does:
    /// on by default. A form may say otherwise
    /// ([`Form::close_on_click_away`](crate::Form::close_on_click_away)).
    #[must_use]
    pub fn close_on_click_away(mut self, on: bool) -> Self {
        self.close_on_click_away = on;
        self
    }

    /// Whether leaving a form with changes not saved asks first, a page's form too: on by
    /// default. Reloading or closing the tab asks in the browser's own words, a link or closing a
    /// dialog in the panel's. A resource's or an action's form may say otherwise
    /// ([`Form::warn_unsaved`](crate::Form::warn_unsaved)).
    ///
    /// ```ignore
    /// Panel::<User>::new().close_on_click_away(false).warn_unsaved(false)
    /// ```
    #[must_use]
    pub fn warn_unsaved(mut self, on: bool) -> Self {
        self.warn_unsaved = on;
        self
    }

    /// Whether every form checks its fields as they are filled in, a page's and an action's form
    /// too: off by default. A form may say otherwise
    /// ([`Form::precognitive`](crate::Form::precognitive),
    /// [`InputForm::precognitive`](crate::InputForm::precognitive)).
    ///
    /// ```ignore
    /// Panel::<User>::new().precognitive(true)
    /// ```
    #[must_use]
    pub const fn precognitive(mut self, on: bool) -> Self {
        self.precognitive = on;
        self
    }

    /// Where every form for a new record goes once the record is created: back where it was
    /// opened from ([`AfterSave::Back`](crate::AfterSave::Back), the default), the record's own
    /// page, or its edit form. A form may say otherwise
    /// ([`Form::after_create`](crate::Form::after_create)).
    ///
    /// ```ignore
    /// Panel::<User>::new().after_create(AfterSave::Edit).after_update(AfterSave::View)
    /// ```
    #[must_use]
    pub const fn after_create(mut self, after: crate::form::AfterSave) -> Self {
        self.after_create = after;
        self
    }

    /// Where every form for a record goes once it is saved: back where it was opened from by
    /// default. A form may say otherwise ([`Form::after_update`](crate::Form::after_update)).
    #[must_use]
    pub const fn after_update(mut self, after: crate::form::AfterSave) -> Self {
        self.after_update = after;
        self
    }

    /// Takes "Create & create another" away from every form for a new record; a form may take
    /// it away alone ([`Form::without_create_another`](crate::Form::without_create_another)).
    #[must_use]
    pub const fn without_create_another(mut self) -> Self {
        self.create_another = false;
        self
    }

    /// How every record's own page shows its values: as values, each as the table shows it
    /// (the default), or as its edit form with every control disabled. A resource may say
    /// otherwise with [`RecordView::style`](crate::RecordView::style).
    #[must_use]
    pub const fn view_style(mut self, style: crate::record_view::ViewStyle) -> Self {
        self.view_style = style;
        self
    }

    /// What every record's own page does with a value the record doesn't hold: shows its
    /// placeholder ([`Empty::Placeholder`](crate::Empty::Placeholder), the default), or leaves
    /// it out, and a section whose values are all empty ([`Empty::Hide`](crate::Empty::Hide)).
    /// A resource or a value may say otherwise with [`RecordView::empty`](crate::RecordView::empty).
    #[must_use]
    pub const fn view_empty(mut self, empty: crate::record_view::Empty) -> Self {
        self.view_empty = empty;
        self
    }

    /// Where a record's own page opens: a page of its own (the default), or a dialog or drawer
    /// over the table, which stays where it was. A resource may say otherwise
    /// ([`RecordView::open_in`](crate::RecordView::open_in)). Without the script the page opens
    /// in every case.
    #[must_use]
    pub const fn view_in(mut self, place: crate::form::Place) -> Self {
        self.view_in = place;
        self
    }

    /// Whether the pickers of belongs-to fields offer a button that creates a related record and
    /// picks it, unless a form or a field says (see [`Form::creatable`](crate::Form::creatable)).
    /// Off by default.
    ///
    /// ```ignore
    /// Panel::<User>::new().creatable_pickers(true)
    /// ```
    #[must_use]
    pub fn creatable_pickers(mut self, on: bool) -> Self {
        self.pickers.creatable = on;
        self
    }

    /// Whether the pickers of belongs-to fields offer a button that changes the picked record,
    /// unless a form or a field says (see [`Form::editable`](crate::Form::editable)). Off by
    /// default.
    #[must_use]
    pub fn editable_pickers(mut self, on: bool) -> Self {
        self.pickers.editable = on;
        self
    }

    /// Refuses to start while a resource names no policy. Without this, everyone who may enter
    /// the panel may do everything with such a resource; turn it on when the panel has users
    /// with different rights, so a forgotten policy can't open a resource to all of them.
    #[must_use]
    pub fn require_policies(mut self) -> Self {
        self.require_policies = true;
        self
    }

    /// The application's own texts in a language, as JSON keyed by the English text: what it calls
    /// its resources, menu groups, columns and values, and any of the panel's texts it words
    /// differently. A column's English text is its label, else its name in words. For a language
    /// of the application's own, these are all the panel has, so they translate the panel's texts
    /// too (the keys of `navis/lang/uk.json`).
    ///
    /// ```ignore
    /// Panel::<User>::new()
    ///     .translations(Language::Uk, include_str!("../lang/uk.json"))
    ///     .translations(Language::custom("cs"), include_str!("../lang/cs.json"))
    /// ```
    ///
    /// ```json
    /// { "Product": "Товар", "Products": "Товари", "Price": "Ціна", "Active": "Активний", "Shop": "Магазин" }
    /// ```
    ///
    /// # Panics
    ///
    /// At start, when the source isn't a JSON object of texts.
    #[must_use]
    pub fn translations(mut self, language: Language, source: impl Into<String>) -> Self {
        self.translations.push((language, source.into()));
        self
    }

    /// What the panel's Content-Security-Policy also allows, such as pictures from another
    /// address:
    ///
    /// ```ignore
    /// use navis::csp::{Csp, Source};
    ///
    /// .content_security_policy(Csp::new().img(Source::host("images.example.com")))
    /// ```
    ///
    /// The panel's policy is `default-src 'self'; script-src 'self'; style-src 'self';
    /// style-src-attr 'unsafe-inline'; img-src 'self' data: blob:; object-src 'none';
    /// base-uri 'self'; frame-ancestors 'self'; form-action 'self'`. Each request's nonce is
    /// added to `script-src` and `style-src`; a template reads it with `csp_nonce()`.
    ///
    /// # Panics
    ///
    /// At start, when a host holds a space, a `;`, a `,` or a quote.
    #[must_use]
    pub fn content_security_policy(mut self, csp: Csp) -> Self {
        self.csp = csp;
        self
    }

    /// The panel's look: colours, fonts, corners, spacing, width, the theme a user starts in and
    /// stylesheets of the application's own. See [`theme`](crate::theme).
    ///
    /// # Panics
    ///
    /// At start, when a colour isn't `#rgb` or `#rrggbb`, a font's name holds more than letters,
    /// digits, spaces and dashes, or an address holds a quote, a space or a bracket.
    #[must_use]
    pub fn theme(mut self, theme: crate::theme::Theme) -> Self {
        self.theme = theme;
        self
    }

    /// A logo in place of the brand's mark and name in the sidebar and on the sign-in page:
    /// `.logo(Logo::new("/img/logo.svg").dark("/img/logo-dark.svg").height(Height::Large))`. The mark
    /// stays for the folded sidebar.
    ///
    /// # Panics
    ///
    /// At start, when an address holds a quote, a space or a bracket, or the height isn't a
    /// positive number.
    #[must_use]
    pub fn logo(mut self, logo: crate::theme::Logo) -> Self {
        self.logo = Some(logo);
        self
    }

    /// The tab's icon, such as `/favicon.svg`; the brand's mark by default.
    ///
    /// # Panics
    ///
    /// At start, when the address holds a quote, a space or a bracket.
    #[must_use]
    pub fn favicon(mut self, url: impl Into<String>) -> Self {
        self.favicon = Some(url.into());
        self
    }

    /// How many sign-in attempts one address may make a minute, whatever accounts they are for.
    /// 5 by default. The framework's own limit stays beside it: five a minute for one account
    /// from one network, counted anew once the password is right.
    ///
    /// # Panics
    ///
    /// At start, when it is 0: a panel limited elsewhere says
    /// [`without_login_limit`](Self::without_login_limit).
    #[must_use]
    pub fn login_attempts(mut self, per_minute: u32) -> Self {
        self.login_attempts = Some(per_minute);
        self
    }

    /// Lets an address try to sign in as often as it likes, for a panel behind a limit of its
    /// own, such as a proxy's. The framework's limit for one account stays, as with
    /// [`login_attempts`](Self::login_attempts).
    #[must_use]
    pub fn without_login_limit(mut self) -> Self {
        self.login_attempts = None;
        self
    }

    /// How a user of the panel is made, which adds the command `navis:user`. It asks for a name,
    /// an email address no user has and a password, then calls this:
    ///
    /// ```ignore
    /// Panel::<User>::new().make_user(async |new: NewUser| {
    ///     create!(User { name: new.name, email: new.email, password: new.password, is_admin: true }).await
    /// })
    /// ```
    ///
    /// Give the user what [`can_access_panel`](PanelUser::can_access_panel) asks for; the command
    /// says when the one it made may not enter. Without `make_user` there is no such command.
    #[must_use]
    pub fn make_user<F, Fut>(mut self, handler: F) -> Self
    where
        U: laravel::model::Model,
        F: Fn(crate::NewUser) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<U>> + Send + 'static,
    {
        self.make_user = Some(crate::commands::UserMaker::of(handler));
        self
    }

    /// A note above the sign-in form, such as "This is a test server" or whom to ask for an
    /// account. Anyone who opens the page reads it. Translated as the panel's own words are: by
    /// `translations` for this text.
    #[must_use]
    pub fn login_note(mut self, note: impl Into<String>) -> Self {
        self.login_note = Some(note.into());
        self
    }

    /// "Forgot your password?" on the sign-in page: a user gives their email address and gets a
    /// link to choose a new password, which works for 60 minutes and once. The page says the
    /// same whether the address has an account or not, and only users who may enter the panel
    /// get the mail. The mail is queued: the application needs a mailer and a queue worker.
    #[must_use]
    pub fn password_reset(mut self) -> Self {
        self.password_reset = true;
        self
    }

    /// Lets only users who have verified their email address into the panel. Anyone else sees a
    /// page that sends them a link, which works for 60 minutes, and can ask for another. The
    /// user type derives `laravel::auth::MustVerifyEmail`; without it this doesn't compile. The
    /// framework then won't start until the application marks a handler of its own
    /// `#[laravel::auth::page(verify_email)]`, routed at `/verify-email/{id}/{hash}`: a small one
    /// that calls `EmailVerification::verify` and redirects is enough (`docs/account.md`).
    #[must_use]
    pub fn email_verification(mut self) -> Self
    where
        U: crate::auth::VerifiesEmail,
    {
        self.verification = Some(crate::auth::Verification::of::<U>());
        self
    }

    /// Two-factor authentication (2FA): a user turns it on in their profile, with an authenticator
    /// app, and signing in then asks for a code after the password, on a page of the panel. The
    /// user type has a `two_factor` field; without it this doesn't compile. The page is the
    /// framework's challenge page too, so the application adds the panel's to its own:
    ///
    /// ```ignore
    /// .with_auth(|auth, _| {
    ///     auth.session::<Users<User>>().discover("navis");
    /// })
    /// ```
    ///
    /// `docs/account.md` has the field, its column and what to do about a lost phone.
    #[must_use]
    pub fn two_factor(mut self) -> Self
    where
        U: crate::two_factor::HasSecondFactor,
    {
        self.second_factor = Some(crate::two_factor::SecondFactor::of::<U>());
        self
    }

    /// The form of the user's details on the profile page, such as their name and email,
    /// built for the signed-in user: `|user| InputForm::new().run(update_profile).fill(user)`.
    /// Its handler saves them; only the application writes its users. Without one the page
    /// shows the name and the email to read.
    ///
    /// When the form has an `email` field and its handler saves a new address, the panel mails
    /// a word of it to the old one.
    #[must_use]
    pub fn profile<F, T, C>(mut self, form: F) -> Self
    where
        F: Fn(&U) -> crate::InputForm<T, C> + Send + Sync + 'static,
        C: crate::Complete,
    {
        self.profile = true;
        self.profile_details = Some(Arc::new(move |user: &dyn std::any::Any| {
            user.downcast_ref::<U>()
                .map(|user| crate::block::Block::from(form(user).named("details")))
        }));
        self
    }

    /// No profile page and no "Profile" in the user menu: for a panel whose accounts are kept
    /// elsewhere, such as by single sign-on.
    #[must_use]
    pub fn without_profile(mut self) -> Self {
        self.profile = false;
        self
    }
}

/// Whether sessions are kept in the browser. What a list was left at isn't, then: a search may hold
/// somebody's name, and browsers drop a session cookie past 4 KB.
fn in_cookie(config: &Config) -> bool {
    config.session.driver == Driver::Cookie
}

impl<U: PanelUser> ServiceProvider for Panel<U> {
    fn config(&self, config: &mut Config, env: &Env) {
        for (_, plugin) in &self.plugins {
            plugin.config(config, env);
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        for (_, plugin) in &self.plugins {
            plugin.boot(app).await?;
        }
        if self.password_reset && app.config().mail.default == "log" {
            tracing::warn!(
                "Navis: `password_reset()` is on, but the mailer is `log`: reset links go to the log, not to the users; set `MAIL_MAILER`"
            );
        }
        let State(settings) = &*app.resolve::<State>().await?;
        let mut resources = settings.resources.values();
        let mut rows = settings.data_tables.values();
        let remembers = resources.any(|resource| resource.remembers(Some(self.remember_lists)))
            || rows.any(|table| table.remembers(Some(self.remember_lists)));
        if in_cookie(app.config()) && remembers {
            tracing::warn!(
                "Navis: lists are asked to open as their users left them, but the session is kept in a cookie, which is no place for that, so they don't; set `SESSION_DRIVER`, such as `database`"
            );
        }
        Ok(())
    }

    fn register(&self, app: &mut Registrar) {
        for (index, (name, plugin)) in self.plugins.iter().enumerate() {
            assert!(
                self.plugins[..index].iter().all(|(other, _)| other != name),
                "Navis: two plugins of the panel are named `{name}`; a plugin is added once, and no other has its `NAME`"
            );
            plugin.register(app);
        }
        // The application's own words come last, so they win over a plugin's.
        let translations = [self.added.translations.as_slice(), &self.translations].concat();
        let i18n = I18n::new(&self.languages, &translations).unwrap_or_else(|error| panic!("Navis: {error}"));
        crate::table::pages_checked(&self.path, "panel", &self.page_sizes, Some(self.per_page));
        // A builder's number: the type would make every call `NonZeroU32::new(5).unwrap()`.
        assert!(
            self.login_attempts != Some(0),
            "Navis: `login_attempts(0)` allows no sign-in; give at least 1, or `.without_login_limit()` for a panel limited elsewhere"
        );
        // A resource's screens may link with `navis::url` as they are built.
        crate::url::start(&self.path);
        let adjusted: Vec<_> = self.added.adjusted.iter().chain(&self.adjusted).collect();
        let resources = resource::all(&self.added.resources, &adjusted);
        // The tables of `#[navis::table_data]` are built and checked as the resources' are.
        let data_tables = crate::table::data::all(&resources.keys().cloned().collect::<Vec<_>>());
        crate::url::without_view(
            resources
                .values()
                .filter(|resource| resource.view_place().is_none())
                .map(|resource| resource.info().resource)
                .collect(),
        );
        crate::relation::check(&resources);
        for resource in resources.values() {
            resource.check_columns(self.form_columns);
            // A resource never names the panel's type of user, which `Panel::<U>` chooses, so
            // only the start can tell a handler written for another type.
            resource.check_users(crate::user::UserType::of::<U>());
            resource.check_needs(&resources);
            resource.borrow_rules(&resources);
        }
        for user in self.search_sources.iter().flat_map(|source| &source.users) {
            user.check(crate::user::UserType::of::<U>(), "the panel's `search_using`");
        }
        if self.require_policies {
            let open: Vec<&str> = resources
                .values()
                .filter(|resource| !resource.has_policy())
                .map(|resource| resource.info().plural.as_str())
                .collect();
            assert!(
                open.is_empty(),
                "Navis: the panel requires policies, and these resources name none: {}. \
                 Write `#[navis::resource(policy = YourPolicy)]` on each.",
                open.join(", ")
            );
        }
        let theme_css = self.theme.css().unwrap_or_else(|error| panic!("Navis: {error}"));
        let logo = self
            .logo
            .as_ref()
            .map(|logo| logo.checked().unwrap_or_else(|error| panic!("Navis: {error}")));
        if let Some(favicon) = &self.favicon {
            crate::theme::safe_url("the favicon", favicon).unwrap_or_else(|error| panic!("Navis: {error}"));
        }
        let slugs: Vec<String> = resources.keys().cloned().collect();
        let every = crate::page::every(&self.added.pages);
        let pages = crate::page::all::<U>(&every, &slugs);
        let dashboard = crate::page::dashboard::<U>(&every);
        crate::menu::check(
            resources
                .values()
                .filter_map(|resource| {
                    let info = resource.info();
                    info.group.map(|group| (group, format!("`{}`", info.plural)))
                })
                .chain(
                    pages
                        .values()
                        .filter_map(|page| page.group.map(|group| (group, format!("the page `{}`", page.name)))),
                )
                .chain(self.menu.iter().filter_map(crate::menu::Item::named_group)),
        );
        let owners: Vec<_> = resources
            .values()
            .map(|resource| {
                let info = resource.info();
                (info.resource, info.slug.clone())
            })
            .collect();
        let started =
            |items: &[crate::menu::Item]| items.iter().map(|item| Arc::new(item.started(&self.path))).collect();
        let mut resource_pages = crate::page::of_resources::<U>(&every, &owners);
        crate::any_record::add_to(&mut resource_pages, &self.added.record_pages, &owners);
        let settings = Arc::new(Settings {
            path: self.path.clone(),
            brand: self.brand.clone(),
            mark: self.mark.clone(),
            density: self.density,
            navigation: self.navigation,
            notice_position: self.notice_position,
            notices_close_after: self.notices_close_after,
            density_switch: self.density_switch,
            theme_switch: self.theme_switch,
            i18n: Arc::new(i18n),
            login_attempts: self.login_attempts,
            login_note: self.login_note.clone(),
            password_reset: self.password_reset,
            verification: self.verification,
            second_factor: self.second_factor,
            profile: self.profile.then(crate::page::profile::<U>),
            profile_details: self.profile_details.clone(),
            timezone: self.timezone.clone(),
            debounce: self.debounce,
            chip_values: self.chip_values,
            bell: self.bell,
            saved_views: self.saved_views,
            share_views: self.share_views.clone(),
            first_day: self.first_day,
            form_columns: self.form_columns,
            related_layout: self.related_layout,
            row_actions: self.row_actions,
            action_content: self.action_content,
            page_sizes: self.page_sizes.clone(),
            per_page: self.per_page.rows(),
            extreme_page_links: self.extreme_page_links,
            remember_lists: (!in_cookie(app.config())).then_some(self.remember_lists),
            close_on_click_away: self.close_on_click_away,
            warn_unsaved: self.warn_unsaved,
            precognitive: self.precognitive,
            after_create: self.after_create,
            after_update: self.after_update,
            create_another: self.create_another,
            view_in: self.view_in,
            view_style: self.view_style,
            view_empty: self.view_empty,
            pickers: self.pickers,
            theme_css,
            light_frame: self.theme.has_light_frame(),
            stylesheets: self.theme.stylesheets().to_vec(),
            default_mode: self.theme.mode(),
            logo,
            favicon: self.favicon.clone(),
            resources,
            data_tables,
            pages,
            dashboard,
            menu: started(&self.menu),
            user_menu: started(&self.user_menu),
            search: self.search.then(|| self.search_sources.clone()),
            resource_pages,
            user_type: resource::short_name(std::any::type_name::<U>()),
            titles: crate::title::Learning::default(),
        });

        app.views().namespace("navis", laravel::embed!("resources/views"));
        app.translations(crate::i18n::FRAMEWORK_TEXTS);
        app.routing().assets("navis", laravel::embed!("public"));
        // The script, joined from `resources/script` by the build script.
        app.routing()
            .assets("navis-script", include!(concat!(env!("OUT_DIR"), "/script.rs")));
        for &(plugin, files) in &self.added.templates {
            app.views().namespace(plugin, files);
        }
        for &(plugin, files) in &self.added.assets {
            app.routing().assets(plugin, files);
        }
        let (texts, choices) = (settings.i18n.clone(), settings.i18n.clone());
        let notices = settings.clone();
        app.views().minijinja(move |environment| {
            // The notices sent with `Notice::send` while the page was drawn.
            let notices = notices.clone();
            let buttons = notices.clone();
            environment.add_function("navis_sent_notices", move |lang: &str, kwargs: Kwargs| {
                let keep: Option<bool> = kwargs.get("keep")?;
                kwargs.assert_all_used()?;
                let sent = crate::shell::sent_views(&notices, lang, keep.unwrap_or_default());
                Ok::<_, Error>(Value::from_serialize(sent))
            });
            // What a button that runs an action is drawn from. A name its resource doesn't list
            // stops the page in a debug build; a release build leaves the button out.
            environment.add_function("navis_row_action", move |resource: &str, name: &str| {
                match crate::shell::row_action(&buttons, resource, name) {
                    Ok(action) => Ok(Value::from_serialize(action)),
                    Err(wrong) if cfg!(debug_assertions) => Err(Error::new(ErrorKind::InvalidOperation, wrong)),
                    Err(wrong) => {
                        tracing::error!("{wrong}; the button is left out");
                        Ok(Value::from(()))
                    }
                }
            });
            environment.add_function(
                "navis_field_shown",
                |state: &JinjaState<'_, '_>, when: Value, old: Option<Value>| {
                    crate::form::draws(state, &when, old.as_ref())
                },
            );
            environment.add_function("navis_progress", |props: Value| {
                crate::block::progress::progress_function(&props)
            });
            environment.add_function("navis_waterfall", |props: Value| {
                crate::block::waterfall::waterfall_function(&props)
            });
            environment.add_function("navis_html_preview", |html: &str, load_images: bool| {
                let nonce = laravel::view::csp_nonce().unwrap_or_default();
                crate::block::html_preview::document(html, load_images, &nonce)
            });
            environment.add_function("navis_template", crate::block::template::template_function);
            environment.add_function("navis_files", crate::block::template::files_function);
            environment.add_function("navis_chart", |state: &JinjaState<'_, '_>, props: Value| {
                crate::block::chart::chart_function(state, &props)
            });
            environment.add_function("svg_icon", |kwargs: Kwargs| icon::icon_function(&kwargs));
            // The panel's `__` and `trans_choice`; the application's own templates keep the
            // framework's, which are there from the version that has translations.
            let framework_s = |name: &str| {
                let mut globals = environment.globals();
                globals.find(|(own, _)| *own == name).map(|(_, function)| function)
            };
            let (get, choice) = (framework_s("__"), framework_s("trans_choice"));
            let texts = texts.clone();
            environment.add_function("__", move |state: &JinjaState<'_, '_>, args: Rest<Value>| {
                crate::i18n::get_function(&texts, get.as_ref(), state, &args)
            });
            let choices = choices.clone();
            environment.add_function("trans_choice", move |state: &JinjaState<'_, '_>, args: Rest<Value>| {
                crate::i18n::choice_function(&choices, choice.as_ref(), state, &args)
            });
            // An avatar without a picture: up to two initials on a colour picked by the name.
            environment.add_function("initials", |kwargs: Kwargs| -> Result<String, Error> {
                let name: Option<&str> = kwargs.get("name")?;
                kwargs.assert_all_used()?;
                Ok(crate::shell::initials_of(name.unwrap_or_default()))
            });
            environment.add_function("initials_hue", |kwargs: Kwargs| -> Result<u16, Error> {
                let name: Option<&str> = kwargs.get("name")?;
                kwargs.assert_all_used()?;
                Ok(crate::shell::hue_of(name.unwrap_or_default()))
            });
        });
        app.instance(State(settings.clone()));
        crate::commands::register(app.commands(), self.make_user.is_some());
        if let Some(maker) = &self.make_user {
            app.instance(maker.clone());
        }

        let path = settings.path.clone();
        let slugs: Vec<String> = settings
            .resources
            .keys()
            .chain(settings.pages.keys())
            .cloned()
            .collect();
        let attempts = settings.login_attempts;
        let (password_reset, verification) = (settings.password_reset, settings.verification.is_some());
        let second_factor = settings.second_factor.is_some();
        let (profile, search) = (settings.profile.is_some(), settings.search.is_some());
        let bell = settings.bell;
        let saved_views = settings.saved_views;
        let policy = Arc::new(Policy::new(&self.csp).unwrap_or_else(|error| panic!("Navis: {error}")));
        let (pages, page_policy) = (settings.clone(), policy.clone());
        app.errors().respond(move |response, error, request| {
            crate::error_page::respond::<U>(&pages, &page_policy, response, error, request)
        });
        // A step's "Next", and a field checked as it is filled in, is a Precognition request to the
        // address its form is sent to.
        use crate::routes::{FormRoute, Precognitive};
        app.routing().web(move |route| {
            route
                .prefix(&path)
                .middleware(csp::content_security_policy(policy))
                .middleware(crate::shell::speak_reader_s_language(settings.clone()))
                .middleware(crate::title::learn_titles(settings.clone()))
                .middleware(crate::answers::remember_answers)
                .middleware(crate::page::remember_visit)
                .middleware(crate::progress::keep_batches(Arc::from(settings.cookie_path())))
                .group(|route| {
                    route.get("/login", routes::show_login::<U>);
                    let login = route.post("/login", routes::login::<U>);
                    if let Some(attempts) = attempts {
                        login.middleware(Throttle::per_minute(attempts).bucket("navis-login"));
                    }
                    route.post("/logout", routes::logout::<U>);
                    if password_reset {
                        route.get("/forgot-password", routes::show_forgot_password::<U>);
                        route.post("/forgot-password", routes::forgot_password::<U>);
                        route.get("/reset-password/{token}", routes::show_reset_password::<U>);
                        route.post("/reset-password/{token}", routes::reset_password::<U>);
                    }
                    if verification {
                        route.get("/verify-email", routes::show_verify_email::<U>);
                        route.post("/verify-email", routes::resend_verification::<U>);
                        route.get("/verify-email/{id}/{hash}", routes::verify_email::<U>);
                    }
                    if second_factor {
                        route.get("/two-factor-challenge", routes::show_two_factor_challenge);
                        route.post("/two-factor-challenge", routes::two_factor_challenge);
                    }
                    if profile {
                        route.get("/profile", routes::profile::<U>);
                        let form = route.post("/profile", routes::profile_submit::<U>);
                        form.precognitive()
                            .middleware(Precognitive::<U>::of(FormRoute::Profile));
                    }
                    route.post("/language", routes::language);
                    route.post("/theme", routes::theme);
                    route.post("/density", routes::density);
                    // Each signed-in user's previews, live ones and pages, share one count; a
                    // pause in typing draws one, so typing stays far below it.
                    let previews = Throttle::per_minute(120).bucket("navis-markdown");
                    route
                        .post("/markdown", routes::markdown::<U>)
                        .middleware(previews.clone());
                    route
                        .post("/markdown/page", routes::markdown_page::<U>)
                        .middleware(previews);
                    if search {
                        // A pause in typing asks once, so typing stays far below it.
                        route
                            .get("/_search", routes::search::<U>)
                            .middleware(Throttle::per_minute(120).bucket("navis-search"));
                    }
                    // Under the panel, not the resource: `/{resource}/columns` would take the
                    // place of saving a record whose key is `columns`.
                    route.post("/columns/{resource}", routes::columns::<U>);
                    route.get("/pick/{resource}/{field}", routes::pick::<U>);
                    route.get("/pick/{resource}/filters/{filter}", routes::pick_filter::<U>);
                    route.get("/related/{resource}/{key}/{relation}", routes::related::<U>);
                    route.get("/related/{resource}/{key}/{relation}/attach", routes::attach_pick::<U>);
                    route.post("/related/{resource}/{key}/{relation}/attach", routes::attach::<U>);
                    route.post("/related/{resource}/{key}/{relation}/detach", routes::detach::<U>);
                    route.post("/related/{resource}/{key}/{relation}/link/{child}", routes::link::<U>);
                    if bell {
                        route.get("/_notices", routes::notices::<U>);
                        route.get("/_notices/count", routes::notice_count::<U>);
                        route.get("/_notices/latest", routes::latest_notices::<U>);
                        route.post("/_notices/read", routes::read_notices::<U>);
                        route.get("/_notices/{id}", routes::open_notice::<U>);
                    }
                    route.get("/_batches/{batch}", routes::batches::<U>);
                    route.post("/_batches/{batch}", routes::stop_batch::<U>);
                    route.get("/", routes::dashboard::<U>);
                    // What a form of the application's own dashboard sends.
                    if dashboard.is_some() {
                        let form = route.post("/", routes::dashboard_submit::<U>);
                        form.precognitive()
                            .middleware(Precognitive::<U>::of(FormRoute::Dashboard));
                    }
                    if cfg!(debug_assertions) {
                        route.get("/components", routes::gallery::<U>);
                    }
                    // The routes under each resource's and each page's own address, written out by
                    // name: one made only of parameters, `/{resource}/{key}`, would take every
                    // address of the host for a panel at the root, the files of `public/` and the
                    // packages' assets under `/vendor` among them.
                    for slug in &slugs {
                        let under = route.prefix(&format!("/{slug}")).middleware(routes::Under::new(slug));
                        under.group(|route| {
                            route.get("/", routes::list::<U>);
                            let form = route.post("/actions/{action}", routes::row_action::<U>);
                            form.precognitive()
                                .middleware(Precognitive::<U>::of(FormRoute::RowAction));
                            let form = route.post("/bulk/{action}", routes::bulk_action::<U>);
                            form.precognitive()
                                .middleware(Precognitive::<U>::of(FormRoute::BulkAction));
                            route.get("/actions/{action}", routes::row_action_page::<U>);
                            route.get("/bulk/{action}", routes::bulk_action::<U>);
                            // Before the fields' actions: `pick` is a picker's, not an action's.
                            route.post("/fields/{field}/pick", routes::choose::<U>);
                            route.post("/{key}/fields/{field}/pick", routes::choose_for_record::<U>);
                            // So is `_options`: what a field that waits for another offers now.
                            route.post("/fields/{field}/_options", routes::options::<U>);
                            route.post("/{key}/fields/{field}/_options", routes::options_for_record::<U>);
                            route.post(
                                "/actions/{action}/fields/{field}/_options",
                                routes::row_action_options::<U>,
                            );
                            route.post(
                                "/bulk/{action}/fields/{field}/_options",
                                routes::bulk_action_options::<U>,
                            );
                            route.post("/fields/{field}/{action}", routes::new_field_action::<U>);
                            route.post("/{key}/fields/{field}/{action}", routes::record_field_action::<U>);
                            route.get("/create", routes::create::<U>);
                            if saved_views {
                                route.post("/_views", routes::save_view::<U>);
                                route.get("/_views/{id}", routes::open_view::<U>);
                                route.post("/_views/{id}", routes::change_view::<U>);
                            }
                            route.get("/_import", routes::import_file::<U>);
                            route
                                .post("/_import", routes::import_upload::<U>)
                                .middleware(LimitUploads::megabytes(crate::import::file::MOST_MEGABYTES));
                            route.get("/_import/example", routes::import_example::<U>);
                            route.get("/_import/{id}", routes::import_columns::<U>);
                            route.post("/_import/{id}", routes::import_choose::<U>);
                            route.get("/_import/{id}/check", routes::import_check_page::<U>);
                            route.post("/_import/{id}/check", routes::import_check::<U>);
                            route.get("/_import/{id}/write", routes::import_write_page::<U>);
                            route.post("/_import/{id}/write", routes::import_write::<U>);
                            route.get("/_import/{id}/unsaved", routes::import_unsaved::<U>);
                            route.get("/export", routes::export::<U>);
                            route.post("/export", routes::export_selected::<U>);
                            let form = route.post("/", routes::store::<U>);
                            form.precognitive().middleware(Precognitive::<U>::of(FormRoute::Store));
                            route.get("/{key}/edit", routes::edit::<U>);
                            route.get("/{key}/{page}", routes::record_page::<U>);
                            route.get("/{key}/export", routes::page_export::<U>);
                            route.get("/{key}/{page}/export", routes::record_page_export::<U>);
                            let form = route.post("/{key}/{page}", routes::record_page_submit::<U>);
                            form.precognitive()
                                .middleware(Precognitive::<U>::of(FormRoute::RecordPage));
                            route.post("/{key}/_cells/{column}", routes::cell::<U>);
                            route.post("/{key}/_move", routes::move_row::<U>);
                            route.get("/{key}", routes::show::<U>);
                            let form = route.post("/{key}", routes::update::<U>);
                            form.precognitive().middleware(Precognitive::<U>::of(FormRoute::Update));
                        });
                    }
                    // An address under the panel's path that no route takes.
                    route.fallback(routes::nowhere::<U>);
                });
        });
    }
}

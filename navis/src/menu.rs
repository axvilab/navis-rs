//! The menu: its groups, what stands under what, and the application's own entries.

use std::any::TypeId;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;

use serde_json::Value;

use crate::block::Badge;
use crate::page::{ErasedPage, PageContext};
use crate::panel::Settings;
use crate::url::{PageRoute, PanelAddress};
use crate::user::PanelUser;
use crate::{Icon, Resource};

/// A group of the menu: a heading over resources and pages, with an icon and a place among the
/// groups. Define it once, as a `const`, and name it wherever a resource or a page goes in it, so
/// a misspelt group doesn't compile:
///
/// ```ignore
/// pub const SALES: MenuGroup = MenuGroup::new("Sales").icon(Icon::Receipt).sort(2);
///
/// impl Resource for Orders {
///     const GROUP: Option<MenuGroup> = Some(SALES);
/// }
///
/// #[navis::page(group = SALES)]
/// async fn reports(cx: PageContext<User>) -> navis::Result<Page> { .. }
/// ```
///
/// The resources and pages without a group come first, then the groups by their `sort`, those of
/// one `sort` in the order they first appear. The heading is translated by the panel's languages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuGroup {
    pub(crate) label: &'static str,
    pub(crate) icon: Option<Icon>,
    pub(crate) sort: i32,
    pub(crate) collapsible: bool,
    pub(crate) collapsed: bool,
}

impl MenuGroup {
    /// A group with the heading `label`, such as "Sales".
    #[must_use]
    pub const fn new(label: &'static str) -> Self {
        Self {
            label,
            icon: None,
            sort: 0,
            collapsible: false,
            collapsed: false,
        }
    }

    /// The icon beside the group's heading.
    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The group's place among the groups, lowest first; `0` by default.
    #[must_use]
    pub const fn sort(mut self, sort: i32) -> Self {
        self.sort = sort;
        self
    }

    /// A click on the group's heading folds it, and the browser remembers it folded or open. A
    /// page of the group opens it. In the top bar every group is a drop-down already.
    #[must_use]
    pub const fn collapsible(mut self) -> Self {
        self.collapsible = true;
        self
    }

    /// It starts folded; makes it collapsible.
    #[must_use]
    pub const fn collapsed(mut self) -> Self {
        self.collapsed = true;
        self.collapsible()
    }

    /// What it shows besides its heading, for the start check's message.
    fn looks(&self) -> String {
        let icon = self
            .icon
            .map_or_else(|| "no icon".to_owned(), |icon| format!("`Icon::{icon:?}`"));
        let folds = match (self.collapsible, self.collapsed) {
            (_, true) => ", collapsed",
            (true, false) => ", collapsible",
            (false, false) => "",
        };
        format!("{icon}, sort {}{folds}", self.sort)
    }
}

/// The entry of the menu that another one stands under: `const UNDER` of a resource.
///
/// ```ignore
/// impl Resource for Refunds {
///     const UNDER: Option<MenuParent> = Some(MenuParent::resource::<Orders>());
/// }
/// ```
///
/// The entries under another show while it, or one of them, is the page that is open. A user who
/// doesn't get the parent finds them in their own group, or in the parent's when they name none.
///
/// The menu is one level deep. As a constant the parent is checked while the code compiles: one
/// that is itself under another entry, or isn't in the menu, doesn't compile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuParent(pub(crate) Entry);

/// An entry that others may stand under, by what names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Resource(TypeId),
    /// A page, by its address.
    Page(&'static str),
}

impl MenuParent {
    /// Under the resource `R`: `MenuParent::resource::<Orders>()`.
    ///
    /// # Panics
    ///
    /// When `R` isn't in the menu or is itself under another entry; in a constant, as `UNDER`
    /// is, that is an error of the compiler.
    #[must_use]
    pub const fn resource<R: Resource>() -> Self {
        Self::of::<R>()
    }

    /// Under a page of your own: `MenuParent::page::<reports>()`, the page
    /// `#[navis::page] async fn reports(..)`.
    ///
    /// # Panics
    ///
    /// When the page is itself under another entry; in a constant, as `UNDER` is, that is an
    /// error of the compiler.
    #[must_use]
    pub const fn page<P: PageRoute + MenuEntry>() -> Self {
        Self::of::<P>()
    }

    /// Under the resource or the page `E`; what `#[navis::page(under = ..)]` writes.
    #[doc(hidden)]
    #[must_use]
    pub const fn of<E: MenuEntry>() -> Self {
        assert!(
            E::IN_MENU,
            "an entry of the menu can't stand under a resource that isn't in the menu (`const IN_MENU: bool = false`)"
        );
        assert!(
            !E::NESTED,
            "an entry of the menu can't stand under one that is itself under another: the menu is one level deep"
        );
        E::SELF
    }
}

/// What has an entry in the menu: a resource, and a page of the panel's own, for which
/// `#[navis::page]` writes it.
#[doc(hidden)]
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no entry in the menu",
    label = "not a resource or a page of the menu",
    note = "an entry stands under a resource, `under = Orders`, or under a page of the panel's own, `under = reports`, \
            the name of an `async fn` marked `#[navis::page]`; a resource's own page (`resource = ..`) isn't in the menu, and \
            nothing stands under the dashboard"
)]
pub trait MenuEntry {
    const IN_MENU: bool;
    /// Whether it is itself under another entry.
    const NESTED: bool;
    const SELF: MenuParent;
}

#[diagnostic::do_not_recommend]
impl<R: Resource> MenuEntry for R {
    const IN_MENU: bool = R::IN_MENU;
    const NESTED: bool = R::UNDER.is_some();
    const SELF: MenuParent = MenuParent(Entry::Resource(TypeId::of::<R>()));
}

/// The entry of the page at `slug`; what `#[navis::page]` writes.
#[doc(hidden)]
#[must_use]
pub const fn page_entry(slug: &'static str) -> MenuParent {
    MenuParent(Entry::Page(slug))
}

/// An entry of the panel's menu, [`Panel::menu`](crate::Panel::menu): it has a group, a place in
/// it and may have a badge.
pub struct InMenu(());

/// An entry of the user menu, [`Panel::user_menu`](crate::Panel::user_menu), in the order
/// written.
pub struct InUserMenu(());

/// An entry of the application's own: a link with a label, in the menu beside the resources and
/// the pages, or in the user menu.
///
/// ```ignore
/// Panel::<User>::new()
///     .menu([
///         MenuItem::link("Shop", "https://shop.example.com").icon(Icon::Store).new_tab(),
///         MenuItem::link("Queue", "/horizon")
///             .group(SYSTEM)
///             .sort(9)
///             .allowed(|cx: &PageContext<User>| cx.user().is_admin)
///             .badge_using(async |cx: PageContext<User>| failed_jobs(&cx).await),
///     ])
///     .user_menu([MenuItem::link("Help", url::page::<help>())])
/// ```
///
/// `U` is the panel's type of user, and `P` where the entry goes, which Rust works out from the
/// method that takes it: `group`, `sort` and `badge_using` don't compile on an entry of the user
/// menu.
#[must_use]
pub struct MenuItem<U, P = InMenu> {
    item: Item,
    place: PhantomData<fn() -> (U, P)>,
}

/// Who gets an entry, and its badge, each with the type of user forgotten.
type Asked = Arc<dyn Fn(&ErasedPage) -> bool + Send + Sync>;
type Badged =
    Arc<dyn Fn(ErasedPage) -> Pin<Box<dyn Future<Output = laravel::Result<Option<Badge>>> + Send>> + Send + Sync>;

/// A [`MenuItem`] with its types forgotten.
#[derive(Clone)]
pub(crate) struct Item {
    pub label: String,
    address: Address,
    pub icon: Option<Icon>,
    pub new_tab: bool,
    group: Option<MenuGroup>,
    sort: i32,
    allowed: Option<Asked>,
    badge: Option<Badged>,
}

/// Where a [`MenuItem`] leads: a text, or an address from [`url`](crate::url).
#[doc(hidden)]
#[derive(Clone)]
pub enum Address {
    Text(String),
    Panel(PanelAddress),
}

impl From<&str> for Address {
    fn from(url: &str) -> Self {
        Self::Text(url.to_owned())
    }
}

impl From<String> for Address {
    fn from(url: String) -> Self {
        Self::Text(url)
    }
}

impl From<PanelAddress> for Address {
    fn from(address: PanelAddress) -> Self {
        Self::Panel(address)
    }
}

impl<U: PanelUser, P> MenuItem<U, P> {
    /// An entry named `label`, translated, that leads to `url`: an address of the panel's,
    /// `url::page::<help>()`, or a text, `"/horizon"`, `"https://shop.example.com"`.
    pub fn link(label: impl Into<String>, url: impl Into<Address>) -> Self {
        Self {
            item: Item {
                label: label.into(),
                address: url.into(),
                icon: None,
                new_tab: false,
                group: None,
                sort: 0,
                allowed: None,
                badge: None,
            },
            place: PhantomData,
        }
    }

    /// Its icon; in the menu a link by default, in the user menu none.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.item.icon = Some(icon);
        self
    }

    /// Opens in a new tab.
    pub fn new_tab(mut self) -> Self {
        self.item.new_tab = true;
        self
    }

    /// Who gets it, from the page's context: `|cx: &PageContext<User>| cx.user().is_admin`. It
    /// hides the entry only; what it leads to keeps its own checks.
    pub fn allowed(mut self, allowed: impl Fn(&PageContext<U>) -> bool + Send + Sync + 'static) -> Self {
        self.item.allowed = Some(Arc::new(move |cx| crate::page::page_allowed(&allowed, cx)));
        self
    }
}

impl<U: PanelUser> MenuItem<U, InMenu> {
    /// The group it stands in, a constant defined once. Without one it stands at the top.
    pub fn group(mut self, group: MenuGroup) -> Self {
        self.item.group = Some(group);
        self
    }

    /// Its place in its group, lowest first; `0` by default. Entries of one `sort` stand as
    /// resources, pages, and then these in the order written.
    pub fn sort(mut self, sort: i32) -> Self {
        self.item.sort = sort;
        self
    }

    /// A badge beside it, worked out for every page that shows the menu, as a resource's `badge`
    /// is, for the users who get the entry: keep it to one quick query, or cache it.
    pub fn badge_using<F, Fut>(mut self, badge: F) -> Self
    where
        F: Fn(PageContext<U>) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<Option<Badge>>> + Send + 'static,
    {
        self.item.badge = Some(Arc::new(move |cx| match cx.typed::<U>() {
            Ok(cx) => Box::pin(badge(cx)),
            Err(error) => Box::pin(async { Err(error) }),
        }));
        self
    }
}

impl<U, P> MenuItem<U, P> {
    pub(crate) fn erased(self) -> Item {
        self.item
    }
}

impl Item {
    /// The item with its address worked out for the panel at `path`.
    ///
    /// # Panics
    ///
    /// At start, when the address is of a kind no link of the panel leads to, such as
    /// `javascript:`.
    pub(crate) fn started(&self, path: &str) -> Self {
        let url = match &self.address {
            Address::Text(url) => url.clone(),
            Address::Panel(address) => address.started(path),
        };
        assert!(
            crate::url::link_address(url.clone()).is_some(),
            "Navis: the menu item `{}` leads to {url:?}, which is no web page, email or phone number",
            self.label
        );
        Self {
            address: Address::Text(url),
            ..self.clone()
        }
    }

    pub(crate) fn url(&self) -> &str {
        match &self.address {
            Address::Text(url) => url,
            Address::Panel(address) => address.as_str(),
        }
    }

    fn lets_in(&self, cx: &ErasedPage) -> bool {
        self.allowed.as_ref().is_none_or(|allowed| allowed(cx))
    }

    /// The group it names and how the start check calls it.
    pub(crate) fn named_group(&self) -> Option<(MenuGroup, String)> {
        self.group
            .map(|group| (group, format!("the menu item `{}`", self.label)))
    }
}

/// The application's own entries one user gets on one page, and their badges.
pub(crate) struct Items {
    menu: Vec<(Arc<Item>, Value)>,
    pub user_menu: Vec<Arc<Item>>,
}

impl Items {
    /// What a page without a menu has.
    pub(crate) const NONE: Self = Self {
        menu: Vec::new(),
        user_menu: Vec::new(),
    };

    /// Asks each entry's `allowed`, and then, for those the user gets, the badge.
    pub(crate) async fn of(settings: &Settings, cx: &ErasedPage) -> laravel::Result<Self> {
        let mut menu = Vec::new();
        for item in settings.menu.iter().filter(|item| item.lets_in(cx)) {
            let badge = match &item.badge {
                Some(badge) => badge(cx.clone()).await?,
                None => None,
            };
            menu.push((item.clone(), badge.map_or(Value::Null, |badge| badge.menu())));
        }
        let user_menu = settings.user_menu.iter().filter(|item| item.lets_in(cx));
        Ok(Self {
            menu,
            user_menu: user_menu.cloned().collect(),
        })
    }
}

/// What an entry of the menu is.
#[derive(Clone, Copy)]
pub(crate) enum Link<'a> {
    Resource(&'a crate::resource::Info),
    Page(&'a str, &'static crate::page::PageRegistration),
    Item(&'a Item, &'a Value),
}

impl<'a> Link<'a> {
    /// The resource it leads to, if it is a resource's.
    pub(crate) fn resource(&self) -> Option<&'a crate::resource::Info> {
        match self {
            Self::Resource(info) => Some(info),
            Self::Page(..) | Self::Item(..) => None,
        }
    }
}

/// An entry, and those under it.
pub(crate) struct Node<'a> {
    pub link: Link<'a>,
    pub children: Vec<Link<'a>>,
}

/// One entry with what places it.
struct Placed<'a> {
    link: Link<'a>,
    entry: Option<Entry>,
    under: Option<Entry>,
    group: Option<MenuGroup>,
    sort: i32,
}

/// The menu one user gets, in order: the entries without a group first, then the groups by their
/// `sort`, those of one `sort` in the order they first appear. In a group, and under an entry,
/// the entries stand by their `sort`; those of one `sort` as resources by their address, pages by
/// theirs, and the application's own in the order written.
pub(crate) fn arranged<'a>(
    settings: &'a Settings,
    resources: &[String],
    pages: &[String],
    items: &'a Items,
) -> Vec<(Option<MenuGroup>, Vec<Node<'a>>)> {
    let resources = settings
        .resources
        .values()
        .map(|resource| resource.info())
        .filter(|info| info.in_menu && resources.contains(&info.slug))
        .map(|info| Placed {
            link: Link::Resource(info),
            entry: Some(Entry::Resource(info.resource)),
            under: info.under.map(|parent| parent.0),
            group: info.group,
            sort: info.sort,
        });
    let mut pages: Vec<_> = settings
        .pages
        .iter()
        // A page with a key in its address is reached by links to one of its keys.
        .filter(|(slug, page)| pages.contains(slug) && !page.keyed)
        .map(|(slug, page)| Placed {
            link: Link::Page(slug, page),
            entry: Some(Entry::Page(page.slug)),
            under: page.under.map(|parent| parent.0),
            group: page.group,
            sort: page.sort,
        })
        .collect();
    pages.sort_by_key(|page| page.sort);
    let items = items.menu.iter().map(|(item, badge)| Placed {
        link: Link::Item(item, badge),
        entry: None,
        under: None,
        group: item.group,
        sort: item.sort,
    });
    let entries: Vec<Placed<'_>> = resources.chain(pages).chain(items).collect();
    let shown: Vec<Entry> = entries.iter().filter_map(|placed| placed.entry).collect();
    let (nested, top): (Vec<_>, Vec<_>) = entries
        .into_iter()
        .partition(|placed| placed.under.is_some_and(|parent| shown.contains(&parent)));

    let mut groups: Vec<(Option<MenuGroup>, Vec<Placed<'_>>)> = vec![(None, Vec::new())];
    for mut placed in top {
        // Under an entry this user doesn't get: in its own group, or else in that entry's.
        if placed.group.is_none() {
            placed.group = placed.under.and_then(|parent| group_of(settings, parent));
        }
        match groups.iter_mut().find(|(group, _)| *group == placed.group) {
            Some((_, entries)) => entries.push(placed),
            None => groups.push((placed.group, vec![placed])),
        }
    }
    // Each sort is stable: what has one `sort` keeps the order above.
    groups.sort_by_key(|(group, _)| group.map(|group| group.sort));
    let under = |parent: Option<Entry>| {
        let mut children: Vec<_> = nested
            .iter()
            .filter(|child| parent.is_some() && child.under == parent)
            .collect();
        children.sort_by_key(|child| child.sort);
        children.into_iter().map(|child| child.link).collect()
    };
    groups
        .into_iter()
        .map(|(group, mut entries)| {
            entries.sort_by_key(|placed| placed.sort);
            let nodes = entries
                .into_iter()
                .map(|placed| Node {
                    link: placed.link,
                    children: under(placed.entry),
                })
                .collect();
            (group, nodes)
        })
        .collect()
}

/// The group of `entry`, whether or not this user sees it.
fn group_of(settings: &Settings, entry: Entry) -> Option<MenuGroup> {
    match entry {
        Entry::Resource(id) => {
            settings
                .resources
                .values()
                .map(|resource| resource.info())
                .find(|info| info.resource == id)?
                .group
        }
        Entry::Page(slug) => settings.pages.get(slug)?.group,
    }
}

/// Stops the application when two groups have one heading but differ in their icon, `sort` or
/// folding; `groups` are each group and who names it.
///
/// A check at start, not a compile error: each resource and page names its group on its own
/// item, and the resources are chosen when the panel is built (`Panel::resource::<R>()`), so no
/// type sees two of them together. The heading is the group's identity in the menu (its key for
/// the remembered fold and its place), so two different groups under one heading would show as
/// one, with the icon and place of whichever came first.
///
/// # Panics
///
/// At start, naming both and what each of them shows.
pub(crate) fn check(groups: impl IntoIterator<Item = (MenuGroup, String)>) {
    let mut seen: Vec<(MenuGroup, String)> = Vec::new();
    for (group, owner) in groups {
        match seen.iter().find(|(known, _)| known.label == group.label) {
            Some((known, first)) => assert!(
                *known == group,
                "Navis: {first} and {owner} name two menu groups with the heading “{}”: {} and {}; \
                 define the group once, as a `const MenuGroup`, and name that constant in both",
                group.label,
                known.looks(),
                group.looks(),
            ),
            None => seen.push((group, owner)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MenuGroup, check};
    use crate::Icon;

    const SALES: MenuGroup = MenuGroup::new("Sales").icon(Icon::Receipt).sort(2);

    #[test]
    fn one_group_named_in_many_places_passes() {
        check([
            (SALES, "`Orders`".to_owned()),
            (MenuGroup::new("Shop"), "`Products`".to_owned()),
            (SALES, "the page `reports`".to_owned()),
        ]);
    }

    #[test]
    #[should_panic(
        expected = "Navis: `Orders` and the page `reports` name two menu groups with the heading “Sales”: \
                    `Icon::Receipt`, sort 2 and no icon, sort 0; define the group once"
    )]
    fn two_groups_with_one_heading_stop_the_start() {
        check([
            (SALES, "`Orders`".to_owned()),
            (MenuGroup::new("Sales"), "the page `reports`".to_owned()),
        ]);
    }
}

//! The menu's groups.

use crate::Icon;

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
}

impl MenuGroup {
    /// A group with the heading `label`, such as "Sales".
    #[must_use]
    pub const fn new(label: &'static str) -> Self {
        Self {
            label,
            icon: None,
            sort: 0,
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

    /// What it shows besides its heading, for the start check's message.
    fn looks(&self) -> String {
        let icon = self
            .icon
            .map_or_else(|| "no icon".to_owned(), |icon| format!("`Icon::{icon:?}`"));
        format!("{icon}, sort {}", self.sort)
    }
}

/// A group named by its heading, as `#[navis::page(group = "Sales")]` did.
#[doc(hidden)]
#[deprecated(
    since = "0.5.0",
    note = "name a `MenuGroup` constant: `pub const SALES: MenuGroup = MenuGroup::new(\"Sales\");` and `group = SALES`"
)]
#[must_use]
pub const fn group_named(label: &'static str) -> MenuGroup {
    MenuGroup::new(label)
}

/// Stops the application when two groups have one heading but differ in their icon or `sort`;
/// `groups` are each group and who names it.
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

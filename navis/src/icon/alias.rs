//! Names for the icons Navis draws itself, which its templates ask for by name
//! (`svg_icon(alias="table.search")`).

use std::collections::HashMap;

use super::Icon;

/// The house in the menu that leads to the dashboard.
pub const NAVIGATION_DASHBOARD: &str = "navigation.dashboard";
/// The button that shows or hides the menu.
pub const SIDEBAR_TOGGLE: &str = "sidebar.toggle";
/// The button on the sidebar that folds it to a rail of icons; turned, it unfolds it.
pub const SIDEBAR_FOLD: &str = "sidebar.fold";
/// The light theme in the user menu.
pub const USER_MENU_THEME_LIGHT: &str = "user-menu.theme-light";
/// The dark theme in the user menu.
pub const USER_MENU_THEME_DARK: &str = "user-menu.theme-dark";
/// Following the system theme, in the user menu.
pub const USER_MENU_THEME_SYSTEM: &str = "user-menu.theme-system";
/// Compact density in the user menu.
pub const USER_MENU_DENSITY_COMPACT: &str = "user-menu.density-compact";
/// Comfortable density in the user menu.
pub const USER_MENU_DENSITY_COMFORTABLE: &str = "user-menu.density-comfortable";
/// Spacious density in the user menu.
pub const USER_MENU_DENSITY_SPACIOUS: &str = "user-menu.density-spacious";
/// The user's profile page, in the user menu.
pub const USER_MENU_PROFILE: &str = "user-menu.profile";
/// Signing out, in the user menu.
pub const USER_MENU_SIGN_OUT: &str = "user-menu.sign-out";
/// Showing the typed password.
pub const AUTH_PASSWORD_SHOW: &str = "auth.password-show";
/// Hiding the typed password again.
pub const AUTH_PASSWORD_HIDE: &str = "auth.password-hide";
/// The table's search box.
pub const TABLE_SEARCH: &str = "table.search";
/// The button that hides and shows columns.
pub const TABLE_COLUMNS: &str = "table.columns";
/// A sortable column that is not sorted.
pub const TABLE_SORT: &str = "table.sort";
/// A column sorted smallest first.
pub const TABLE_SORT_ASCENDING: &str = "table.sort-ascending";
/// A column sorted largest first.
pub const TABLE_SORT_DESCENDING: &str = "table.sort-descending";
/// True in a boolean column.
pub const TABLE_BOOLEAN_TRUE: &str = "table.boolean-true";
/// False in a boolean column.
pub const TABLE_BOOLEAN_FALSE: &str = "table.boolean-false";
/// Copying a cell's value.
pub const TABLE_COPY: &str = "table.copy";
/// The previous page.
pub const TABLE_PREVIOUS: &str = "table.previous";
/// The next page.
pub const TABLE_NEXT: &str = "table.next";
/// The first page of a list.
pub const TABLE_FIRST: &str = "table.first";
/// The last page of a list.
pub const TABLE_LAST: &str = "table.last";
/// The empty state of a table with no records.
pub const TABLE_EMPTY_STATE: &str = "table.empty-state";
/// Between breadcrumbs, left to right.
pub const BREADCRUMBS_SEPARATOR: &str = "breadcrumbs.separator";
/// Between breadcrumbs, right to left.
pub const BREADCRUMBS_SEPARATOR_RTL: &str = "breadcrumbs.separator-rtl";
/// The link back to the previous level, on small screens.
pub const BREADCRUMBS_BACK: &str = "breadcrumbs.back";

/// Every alias with its default icon.
const DEFAULTS: &[(&str, Icon)] = &[
    (NAVIGATION_DASHBOARD, Icon::House),
    (SIDEBAR_TOGGLE, Icon::PanelLeft),
    (SIDEBAR_FOLD, Icon::ChevronsLeft),
    (USER_MENU_THEME_LIGHT, Icon::Sun),
    (USER_MENU_THEME_DARK, Icon::Moon),
    (USER_MENU_THEME_SYSTEM, Icon::Monitor),
    (USER_MENU_DENSITY_COMPACT, Icon::Rows4),
    (USER_MENU_DENSITY_COMFORTABLE, Icon::Rows3),
    (USER_MENU_DENSITY_SPACIOUS, Icon::Rows2),
    (USER_MENU_PROFILE, Icon::CircleUser),
    (USER_MENU_SIGN_OUT, Icon::LogOut),
    (AUTH_PASSWORD_SHOW, Icon::Eye),
    (AUTH_PASSWORD_HIDE, Icon::EyeOff),
    (TABLE_SEARCH, Icon::Search),
    (TABLE_COLUMNS, Icon::Columns3),
    (TABLE_SORT, Icon::ChevronsUpDown),
    (TABLE_SORT_ASCENDING, Icon::ChevronUp),
    (TABLE_SORT_DESCENDING, Icon::ChevronDown),
    (TABLE_BOOLEAN_TRUE, Icon::CircleCheck),
    (TABLE_BOOLEAN_FALSE, Icon::CircleX),
    (TABLE_COPY, Icon::Copy),
    (TABLE_PREVIOUS, Icon::ChevronLeft),
    (TABLE_NEXT, Icon::ChevronRight),
    (TABLE_EMPTY_STATE, Icon::Inbox),
    (TABLE_FIRST, Icon::ChevronsLeft),
    (TABLE_LAST, Icon::ChevronsRight),
    (BREADCRUMBS_SEPARATOR, Icon::ChevronRight),
    (BREADCRUMBS_SEPARATOR_RTL, Icon::ChevronLeft),
    (BREADCRUMBS_BACK, Icon::ArrowLeft),
];

/// The panel's interface icons: the defaults with the app's replacements.
#[derive(Clone, Debug)]
pub(crate) struct IconSet {
    icons: HashMap<&'static str, Icon>,
}

impl IconSet {
    /// The defaults with `overrides` laid over them.
    ///
    /// # Errors
    ///
    /// When an override names an alias Navis does not have.
    pub(crate) fn new(overrides: &[(String, Icon)]) -> Result<Self, String> {
        let mut icons: HashMap<&'static str, Icon> = DEFAULTS.iter().copied().collect();
        for (alias, icon) in overrides {
            let Some((known, _)) = DEFAULTS.iter().find(|(known, _)| known == alias) else {
                return Err(format!("Navis has no icon named `{alias}`"));
            };
            icons.insert(known, *icon);
        }
        Ok(Self { icons })
    }

    /// The icon for `alias`.
    #[must_use]
    pub(crate) fn get(&self, alias: &str) -> Option<Icon> {
        self.icons.get(alias).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::{IconSet, TABLE_SEARCH};
    use crate::Icon;

    #[test]
    fn overrides_replace_defaults_and_unknown_aliases_are_refused() {
        let set = IconSet::new(&[(TABLE_SEARCH.to_string(), Icon::ScanSearch)]).unwrap();
        assert_eq!(set.get(TABLE_SEARCH), Some(Icon::ScanSearch));
        assert_eq!(set.get("table.copy"), Some(Icon::Copy));
        assert!(IconSet::new(&[("table.serch".to_string(), Icon::Search)]).is_err());
    }
}

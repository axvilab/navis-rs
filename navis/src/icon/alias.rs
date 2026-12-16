//! Names for the icons Navis draws itself, which its templates ask for by name
//! (`svg_icon(alias="table.search")`).

use super::Icon;

/// The icon Navis draws as `alias`.
pub(crate) fn by_alias(alias: &str) -> Option<Icon> {
    Some(match alias {
        "sidebar.toggle" => Icon::PanelLeft,
        // Turned, it unfolds the sidebar.
        "sidebar.fold" => Icon::ChevronsLeft,
        "user-menu.theme-light" => Icon::Sun,
        "user-menu.theme-dark" => Icon::Moon,
        "user-menu.theme-system" => Icon::Monitor,
        "user-menu.density-compact" => Icon::Rows4,
        "user-menu.density-comfortable" => Icon::Rows3,
        "user-menu.density-spacious" => Icon::Rows2,
        "auth.password-show" => Icon::Eye,
        "auth.password-hide" => Icon::EyeOff,
        "table.search" => Icon::Search,
        "table.columns" => Icon::Columns3,
        "table.sort" => Icon::ChevronsUpDown,
        "table.sort-ascending" => Icon::ChevronUp,
        "table.sort-descending" => Icon::ChevronDown,
        "table.copy" => Icon::Copy,
        "table.previous" => Icon::ChevronLeft,
        "table.next" => Icon::ChevronRight,
        "table.empty-state" => Icon::Inbox,
        "table.first" => Icon::ChevronsLeft,
        "table.last" => Icon::ChevronsRight,
        "breadcrumbs.separator" => Icon::ChevronRight,
        "breadcrumbs.separator-rtl" => Icon::ChevronLeft,
        "breadcrumbs.back" => Icon::ArrowLeft,
        _ => return None,
    })
}

//! Two menu groups with one heading but another icon or place would show as one group, so the
//! application doesn't start. In a binary of its own: the items below break every app built here.

mod support;

use navis::{Icon, MenuGroup, Page, PageContext, Resource};
use support::{Product, User, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
    const GROUP: Option<MenuGroup> = Some(MenuGroup::new("Shop").icon(Icon::Store));
}

/// The same heading, written again without the icon.
#[navis::page(group = MenuGroup::new("Shop"))]
async fn shelf(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Shelf"))
}

#[tokio::test]
#[should_panic(
    expected = "Navis: `Products` and the page `shelf` name two menu groups with the heading “Shop”: \
                `Icon::Store`, sort 0 and no icon, sort 0; define the group once, as a `const MenuGroup`, \
                and name that constant in both"
)]
async fn two_groups_with_one_heading_stop_the_application() {
    let _ = support::app(sqlite()).await;
}

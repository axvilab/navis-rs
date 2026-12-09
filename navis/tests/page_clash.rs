mod support;

use navis::{Page, PageContext, Resource};
use support::{Product, User};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
}

/// A page at the address the products' resource has.
#[navis::page(slug = "products")]
async fn shelf(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Shelf"))
}

#[tokio::test]
#[should_panic(expected = "the page `shelf` and a resource both have the address `products`")]
async fn a_page_and_a_resource_may_not_share_an_address() {
    let _ = support::app(support::sqlite()).await;
}

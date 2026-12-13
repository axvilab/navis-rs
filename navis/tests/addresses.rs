//! The addresses of the panel's screens, built from types by `navis::url`.

mod support;

use laravel::model::create;
use navis::{Actions, Page, PageContext, RecordContext, Resource, url};
use support::{Order, Product, User, app, products, sqlite};

pub struct Products;

#[navis::resource]
impl Resource for Products {
    type Model = Product;
}

/// Orders open in their form: they have no page of their own.
pub struct Orders;

#[navis::resource]
impl Resource for Orders {
    type Model = Order;
    const SLUG: Option<&'static str> = Some("sales");

    fn actions(actions: Actions<Order>) -> Actions<Order> {
        actions.without_view()
    }
}

#[navis::page(slug = "figures")]
async fn reports(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Reports"))
}

#[navis::page(resource = Products)]
async fn import(_cx: PageContext<User>) -> navis::Result<Page> {
    Ok(Page::new("Import"))
}

#[navis::page(resource = Products)]
async fn stock_count(cx: RecordContext<User, Product>) -> navis::Result<Page> {
    Ok(Page::new(cx.record().name.clone()))
}

#[tokio::test]
async fn addresses_follow_the_resources_and_the_pages() -> laravel::Result<()> {
    let (app, _admin, _clerk) = app(sqlite()).await?;
    products(&app, 7).await?;
    let rope = app.scope(async || Product::find(7).await).await?.expect("product 7");

    assert_eq!(url::list::<Products>().as_str(), "/admin/products");
    assert_eq!(url::create::<Products>().as_str(), "/admin/products/create");
    assert_eq!(url::record::<Products>(&rope).as_str(), "/admin/products/7");
    assert_eq!(url::edit::<Products>(&rope).as_str(), "/admin/products/7/edit");
    assert_eq!(url::page::<reports>().as_str(), "/admin/figures");
    assert_eq!(url::page::<import>().as_str(), "/admin/products/import");
    assert_eq!(
        url::record_page::<stock_count>(&rope).as_str(),
        "/admin/products/7/stock-count"
    );
    // A link takes the address as it takes a `String`.
    assert_eq!(String::from(url::list::<Orders>()), "/admin/sales");
    assert_eq!(url::list::<Orders>().to_string(), "/admin/sales");
    Ok(())
}

#[tokio::test]
async fn a_record_without_a_page_of_its_own_leads_to_its_form() -> laravel::Result<()> {
    let (app, _admin, _clerk) = app(sqlite()).await?;
    let order = app.scope(async || create!(Order { reference: "A-3" }).await).await?;
    assert_eq!(url::record::<Orders>(&order).as_str(), "/admin/sales/1/edit");
    Ok(())
}

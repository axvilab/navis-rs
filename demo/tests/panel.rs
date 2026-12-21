//! The panel tested over HTTP with `navis::testing`, on the demo's own data.

use app::admin::{
    Addresses, Collections, Customers, Orders, Products, StoreCollection, StoreCustomer, StoreOrder, StoreProduct,
    UNARCHIVE,
};
use app::models::{Address, Category, Collection, Customer, Order, OrderLine, OrderStatus, Product, Status, User};
use app::reports::reports;
use app::seeders::demo;
use laravel::Application;
use laravel::testing::MakesHttpRequests;
use navis::ActionName;
use navis::testing::PanelTesting;

const REFUND: ActionName<Orders> = ActionName::new("Refund");

/// The demo with a database of its own in memory, filled as `db:seed` fills it.
fn create() -> Application {
    app::app::configure()
        .expect("the demo's settings are right")
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DATABASE_URL", "sqlite::memory:")
        .refresh_database()
        .seed(demo)
        .create()
}

async fn user(email: &str) -> laravel::Result<User> {
    User::query().filter(User::email.eq(email)).first_or_fail().await
}

#[laravel::test(app = create)]
async fn the_unpaid_tab_shows_a_customers_placed_orders(app: Application) -> laravel::Result<()> {
    let panel = app.panel_as(&user("demo@example.com").await?);
    let placed = Order::query()
        .filter(Order::status.eq(OrderStatus::Placed))
        .first_or_fail()
        .await?;
    let customer = Customer::find_or_fail(placed.customer_id).await?;
    let orders = customer.orders().get().await?;
    let (unpaid, others): (Vec<_>, Vec<_>) = orders.iter().partition(|order| order.status == OrderStatus::Placed);

    panel
        .list::<Orders>()
        .tab("Unpaid")
        .filter(Order::customer, [&customer])
        .await
        .assert_shows(unpaid)
        .assert_missing(others);
    Ok(())
}

#[laravel::test(app = create)]
async fn the_storekeeper_does_not_see_what_the_products_cost(app: Application) -> laravel::Result<()> {
    let panel = app.panel_as(&user("storekeeper@example.com").await?);

    panel
        .list::<Products>()
        .await
        .assert_column_missing(Product::cost_cents);
    panel.visit::<reports>().await.assert_ok();
    app.panel_as(&user("customer@example.com").await?)
        .visit::<reports>()
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test(app = create)]
async fn a_product_is_created_and_changed(app: Application) -> laravel::Result<()> {
    let panel = app.panel_as(&user("demo@example.com").await?);

    let nameless = panel.create::<Products>().fill(StoreProduct::sku, "LAMP-1").await;
    nameless.assert_invalid(&["name"]);

    let saved = panel
        .create::<Products>()
        .fill(StoreProduct::name, "Anchor lamp")
        .fill(StoreProduct::sku, "LAMP-1")
        .fill(StoreProduct::category, Category::Navigation)
        .fill(StoreProduct::price_cents, 4_900)
        .fill(StoreProduct::stock, 3)
        .fill(StoreProduct::status, Status::Active)
        .await;
    saved.assert_saved();
    let lamp = Product::query()
        .filter(Product::sku.eq("LAMP-1"))
        .first_or_fail()
        .await?;
    assert_eq!((lamp.price_cents, lamp.stock), (4_900, 3));

    panel
        .edit::<Products>(&lamp)
        .fill(StoreProduct::is_featured, true)
        .await
        .assert_saved();
    let lamp = Product::find_or_fail(lamp.id).await?;
    assert!(lamp.is_featured);
    assert_eq!(lamp.price_cents, 4_900, "what wasn't filled in stays");
    Ok(())
}

#[laravel::test(app = create)]
async fn only_what_is_archived_goes_back_on_sale(app: Application) -> laravel::Result<()> {
    let panel = app.panel_as(&user("demo@example.com").await?);
    let product = async |status: Status| {
        Product::query()
            .filter(Product::status.eq(status))
            .first_or_fail()
            .await
    };

    panel
        .run(UNARCHIVE, &product(Status::Archived).await?)
        .await
        .assert_notice("Back on sale");
    panel
        .run(UNARCHIVE, &product(Status::Active).await?)
        .await
        .assert_forbidden();
    Ok(())
}

#[laravel::test(app = create)]
async fn a_refund_needs_a_reason(app: Application) -> laravel::Result<()> {
    let panel = app.panel_as(&user("demo@example.com").await?);
    let paid = Order::query()
        .filter(Order::status.eq(OrderStatus::Paid))
        .first_or_fail()
        .await?;

    panel.run(REFUND, &paid).await.assert_invalid(&["reason"]);
    Ok(())
}

#[laravel::test(app = create)]
async fn what_is_taken_is_said_under_its_field(app: Application) -> laravel::Result<()> {
    let panel = app.panel_as(&user("demo@example.com").await?);
    let order = Order::query().first_or_fail().await?;
    let customer = Customer::query().first_or_fail().await?;
    let collection = Collection::query().first_or_fail().await?;

    let taken = panel
        .create::<Orders>()
        .fill(StoreOrder::number, order.number.as_str())
        .fill(StoreOrder::customer_id, customer.id)
        .fill(StoreOrder::status, OrderStatus::Placed)
        .fill(StoreOrder::total_cents, 4_900)
        .fill(StoreOrder::placed_at, order.placed_at);
    taken.await.assert_invalid(&["number"]);
    let taken = panel
        .create::<Customers>()
        .fill(StoreCustomer::name, "Olena")
        .fill(StoreCustomer::email, customer.email.as_str())
        .fill(StoreCustomer::city, "Kyiv");
    taken.await.assert_invalid(&["email"]);
    let taken = panel
        .create::<Collections>()
        .fill(StoreCollection::name, collection.name.as_str());
    taken.await.assert_invalid(&["name"]);

    panel.edit::<Orders>(&order).await.assert_saved();
    panel.edit::<Customers>(&customer).await.assert_saved();
    panel.edit::<Collections>(&collection).await.assert_saved();
    Ok(())
}

#[laravel::test(app = create)]
async fn the_panel_opens_after_everything_is_deleted(app: Application) -> laravel::Result<()> {
    let admin = user("demo@example.com").await?;
    let panel = app.panel_as(&admin);
    let home = async || {
        app.get("/admin?_parts=all").acting_as(&admin).await.assert_ok();
        panel.visit::<reports>().await.assert_ok();
        for list in [
            "users",
            "products",
            "collections",
            "customers",
            "addresses",
            "orders",
            "order-lines",
            "notes",
        ] {
            app.get(format!("/admin/{list}")).acting_as(&admin).await.assert_ok();
        }
        for order in Order::query().limit(3).get().await? {
            panel.record::<Orders>(&order).await.assert_ok();
        }
        for address in Address::query().limit(3).get().await? {
            panel.record::<Addresses>(&address).await.assert_ok();
        }
        laravel::Result::Ok(())
    };

    let ordered = OrderLine::query().distinct().pluck(OrderLine::product_id).await?;
    panel
        .run_on(ActionName::<Products>::new("delete"), &Product::all().await?)
        .await;
    let left: Vec<i64> = Product::all().await?.iter().map(|product| product.id).collect();
    assert!(
        !left.is_empty() && left.iter().all(|id| ordered.contains(id)),
        "only what was ordered stays"
    );
    panel
        .run_on(ActionName::<Customers>::new("delete"), &Customer::all().await?)
        .await;
    assert!(Customer::query().exists().await?, "a customer with orders stays");
    home().await?;

    let orders = Order::all().await?;
    panel
        .run_on(ActionName::<Orders>::new("delete"), &orders[..orders.len() / 2])
        .await;
    home().await?;
    panel
        .run_on(ActionName::<Addresses>::new("delete"), &Address::all().await?)
        .await;
    home().await?;
    panel
        .run_on(ActionName::<Orders>::new("delete"), &Order::all().await?)
        .await;
    assert!(!OrderLine::query().exists().await?, "an order's lines go with it");
    panel
        .run_on(ActionName::<Customers>::new("delete"), &Customer::all().await?)
        .await;
    panel
        .run_on(ActionName::<Products>::new("delete"), &Product::all().await?)
        .await;
    assert!(!Product::query().exists().await?);
    home().await
}

#[laravel::test(app = create)]
async fn a_phone_names_each_event_by_its_words_not_its_badge(app: Application) -> laravel::Result<()> {
    let page = app
        .panel_as(&user("demo@example.com").await?)
        .visit::<app::activity::activity>()
        .await;
    page.assert_ok()
        .assert_see("<td data-col=\"what\" data-align=\"start\" data-label=\"About\" data-first")
        .assert_dont_see("data-label=\"What\" data-first");
    Ok(())
}

#[laravel::test(app = create)]
async fn the_latest_activity_has_orders_and_notes(app: Application) -> laravel::Result<()> {
    let page = app
        .panel_as(&user("demo@example.com").await?)
        .visit::<app::activity::activity>()
        .await;
    page.assert_ok()
        .assert_see("data-key=\"order-")
        .assert_see("data-key=\"note-");
    Ok(())
}

#[laravel::test(app = create)]
async fn a_rate_opens_on_a_page_of_its_own(app: Application) -> laravel::Result<()> {
    use laravel::testing::prelude::*;
    let panel = app.panel_as(&user("demo@example.com").await?);
    panel
        .visit::<app::shipping::shipping_rates>()
        .await
        .assert_ok()
        .assert_see("/admin/shipping-rate/R-12");
    let rate = app
        .get("/admin/shipping-rate/R-01")
        .acting_as(&user("demo@example.com").await?)
        .await;
    rate.assert_ok()
        .assert_see("Post to Domestic, up to 2 kg")
        .assert_see("$4.50");
    app.get("/admin/shipping-rate/R-99")
        .acting_as(&user("demo@example.com").await?)
        .await
        .assert_not_found();
    Ok(())
}

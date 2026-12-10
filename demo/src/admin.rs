//! The shop's resources in the panel.

use laravel::auth::policy;
use laravel::http::UploadedFile;
use laravel::model::joined;
use laravel::time::Timestamp;
use laravel::time::civil::{Date, Time};
use navis::block::{Button, Callout, Grid, Stat};
use navis::{
    Action, Actions, Color, Columns, Currency, Direction, Done, Empty, FileKind, Form, Icon, Notice, PageContext,
    Place, RecordContext, RecordView, Relations, Resource, RowActions, Screen, Screens, Table, Values,
};

use std::collections::BTreeMap;

use crate::models::{
    BoxItem, Category, Collection, Customer, Finish, Order, OrderLine, OrderStatus, Origin, Placement, Product, Status,
    User,
};

/// What the product form may write.
#[laravel::input(fills = Product)]
#[validate(anyone)]
pub struct StoreProduct {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(required, max_length(20))]
    pub sku: String,
    pub category: Category,
    pub origin: Option<Origin>,
    #[validate(min_value(0))]
    pub price_cents: i64,
    #[validate(min_value(0))]
    pub stock: i32,
    pub sale_ends_at: Option<Timestamp>,
    pub status: Status,
    pub is_featured: bool,
    pub released_on: Option<Date>,
    #[validate(max_length(10_000))]
    pub description: Option<String>,
    #[fill(skip)]
    #[validate(image, max_kilobytes(4096))]
    pub photo: Option<UploadedFile>,
    #[fill(skip)]
    #[validate(max_items(8), each(image, max_kilobytes(4096)))]
    pub gallery: Vec<UploadedFile>,
    #[fill(skip)]
    #[validate(max_items(8), distinct, each(max_length(24)))]
    pub tags: Vec<String>,
    #[fill(skip)]
    pub finishes: Vec<Finish>,
    #[fill(skip)]
    #[validate(max_items(20))]
    pub contents: Vec<BoxItem>,
    #[fill(skip)]
    #[validate(each(max_length(60)))]
    pub specs: BTreeMap<String, String>,
    #[fill(skip)]
    #[validate(max_items(10))]
    pub collections: Vec<i64>,
}

/// What restocking a product asks: how many came in.
#[laravel::input]
#[validate(anyone)]
pub struct Restock {
    #[validate(min_value(1), max_value(10_000))]
    pub quantity: i32,
    /// The time of day the delivery came.
    pub arrived: Option<Time>,
    #[validate(max_length(200))]
    pub note: Option<String>,
}

pub struct Products;

#[navis::resource(
    input = StoreProduct,
    files(photo, gallery),
    json(tags, finishes, contents, specs),
    sync(collections(join = Placement))
)]
impl Resource for Products {
    type Model = Product;
    const ICON: Icon = Icon::Package;
    const GROUP: Option<&'static str> = Some("Shop");

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::name)
            .searchable()
            .sortable()
            .description(|product: &Product| product.sku.clone())
            .tooltip(|product: &Product| first_line(product.description.as_deref()))
            .column(Product::sku)
            .label("SKU")
            .searchable()
            .copyable()
            .hidden_by_default()
            .column(Product::category)
            .badge()
            .sortable()
            .icon_for(Category::Rope, Icon::Cable)
            .icon_for(Category::Anchors, Icon::Anchor)
            .icon_for(Category::Navigation, Icon::Compass)
            .icon_for(Category::Safety, Icon::LifeBuoy)
            .group("Price and stock", |group| {
                group
                    .column(Product::price_cents)
                    .label("Price")
                    .money_minor(Currency::USD)
                    .sortable()
                    .column(Product::stock)
                    .numeric(0)
                    .sortable()
                    .toggleable()
                    .computed("stock_value", |product: &Product| {
                        product.price_cents * i64::from(product.stock)
                    })
                    .label("Stock value")
                    .money_minor(Currency::USD)
                    .hidden_by_default()
            })
            .column(Product::status)
            .badge()
            .color(Status::Active, Color::Success)
            .color(Status::Draft, Color::Warning)
            .color(Status::Archived, Color::Neutral)
            .column(Product::is_featured)
            .label("Featured")
            .toggleable()
            .column(Product::released_on)
            .label("Released")
            .placeholder("Not yet")
            .sortable()
            .toggleable()
            .column(Product::origin)
            .label("Made in")
            .searchable()
            .visible_from(Screen::Wide)
            .toggleable()
            .column(Product::collections)
            .at_most(2)
            .toggleable()
            .column(Product::updated_at)
            .label("Updated")
            .since()
            .hidden_by_default()
            .reorderable_columns()
            .row_actions(RowActions::FirstInline(1))
            .filter(Product::status)
            .filter(Product::category)
            .filter(Product::collections)
            .filter(Product::origin)
            .filter(Product::is_featured)
            .filter(Product::price_cents)
            .filter(Product::released_on)
            .filter(Product::updated_at)
            .default_sort(Product::name, Direction::Ascending)
            .export_csv()
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(
                Action::new("Restock")
                    .icon(Icon::PackagePlus)
                    .color(Color::Success)
                    .confirm("How many :title came in?")
                    .allowed(|_: &PageContext<User>, product: &Product| product.status != Status::Archived)
                    .on_record(true)
                    .run(async |cx: RecordContext<User, Product>, restock: Restock| {
                        let mut product = cx.record().clone();
                        let stock = product.stock.saturating_add(restock.quantity);
                        product.update().stock(stock).await?;
                        Ok(Done::notice("Restocked"))
                    })
                    .form(|form| {
                        form.field_named("arrived")
                            .label("Arrived at")
                            .field_named("note")
                            .helper("Kept with the delivery, not shown in the shop.")
                    }),
            )
            .row(
                Action::new("Feature")
                    .icon(Icon::Star)
                    .color(Color::Warning)
                    .confirm("Show :title on the shop's front page?")
                    .allowed(|_: &PageContext<User>, product: &Product| {
                        !product.is_featured && product.status == Status::Active
                    })
                    .on_record(true)
                    .run(async |cx: RecordContext<User, Product>| {
                        let mut product = cx.record().clone();
                        product.update().is_featured(true).await?;
                        Ok(Done::notice("Featured"))
                    }),
            )
            .bulk(
                Action::new("Feature")
                    .icon(Icon::Star)
                    .run_many(async |products: Vec<Product>| {
                        for mut product in products {
                            product.update().is_featured(true).await?;
                        }
                        Ok(Done::notice("Featured"))
                    }),
            )
            .bulk(
                Action::new("Archive")
                    .icon(Icon::Archive)
                    .confirm("Archive the selected product?|Archive :count selected products?")
                    .run_many(async |products: Vec<Product>| {
                        for mut product in products {
                            product.update().status(Status::Archived).is_featured(false).await?;
                        }
                        Ok(Done::notice(
                            Notice::new("Archived")
                                .color(Color::Info)
                                .body("Archived products stay out of the shop."),
                        ))
                    }),
            )
    }

    /// A product's page shows what it has: values it doesn't hold are left out.
    fn view(view: RecordView<Product>) -> RecordView<Product> {
        view.empty(Empty::Hide)
    }

    fn form(form: Form<Product>) -> Form<Product> {
        form.create_in(Place::Modal)
            .edit_in(Place::Drawer)
            .field(Product::sku)
            .label("SKU")
            .helper("Printed on the label; it can't be reused.")
            .suffix_action(Action::new("Generate a SKU").icon(Icon::WandSparkles).run_form(
                async |_product: Option<Product>, form: Values<Product>| {
                    // The category the form holds now gives the SKU its first letters; the
                    // shop's own before one is chosen.
                    let category = form.text(Product::category).unwrap_or("hs");
                    let letters: String = category.chars().take(3).collect();
                    let sku = format!("{}-{}", letters.to_uppercase(), laravel::str::random(5).to_uppercase());
                    Ok(Done::set(Product::sku, sku))
                },
            ))
            .field(Product::category)
            .searchable()
            .field(Product::origin)
            .label("Made in")
            .section("Price and stock")
            .columns(Columns::Three)
            .field(Product::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .field(Product::sale_ends_at)
            .label("Sale ends")
            .section("Visibility")
            .section_description("Who sees the product in the shop, and since when.")
            .field(Product::status)
            .searchable()
            .field(Product::is_featured)
            .label("Featured")
            .helper("Shown on the shop's front page.")
            .field(Product::released_on)
            .label("Released")
            .visible_when(Product::status, Status::Active)
            .section("Details")
            .section_description("What the shop page shows under the photo.")
            .field(Product::description)
            .markdown()
            .field(Product::collections)
            .helper("Where the shop shows it besides its category.")
            .field(Product::tags)
            .helper("Words people search the shop by.")
            .field(Product::finishes)
            .field(Product::contents)
            .field(Product::specs)
            .label("Specifications")
            .field(Product::photo)
            .accept(FileKind::Image)
            .helper("PNG, JPG or WebP, up to 4 MB.")
            .wide()
            .field(Product::gallery)
            .accept(FileKind::Image)
            .helper("Up to 8 more photos, 4 MB each.")
            .wide()
    }
}

/// Generated from the model: every column the model shows. Its policy lets admins delete anyone
/// but themselves.
pub struct Users;

pub struct UserPolicy;

#[policy]
impl UserPolicy {
    pub fn view_any(user: &User) -> bool {
        user.is_admin
    }
    pub fn create(user: &User) -> bool {
        user.is_admin
    }
    pub fn view(user: &User, _other: &User) -> bool {
        user.is_admin
    }
    pub fn update(user: &User, _other: &User) -> bool {
        user.is_admin
    }
    pub fn delete(user: &User, other: &User) -> bool {
        user.is_admin && user.id != other.id
    }
}

#[navis::resource(policy = UserPolicy)]
impl Resource for Users {
    type Model = User;
    const ICON: Icon = Icon::Users;

    /// A few values: the page opens over the table.
    fn view(view: RecordView<User>) -> RecordView<User> {
        view.open_in(Place::Modal)
    }
}

/// What the customer form may write.
#[laravel::input(fills = Customer)]
#[validate(anyone)]
pub struct StoreCustomer {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(required, email)]
    pub email: String,
    #[validate(required, max_length(60))]
    pub city: String,
    #[fill(skip)]
    pub wishlist: Vec<i64>,
}

/// The shop's customers, which the orders pick from. A customer's page shows what they bought
/// last, their orders, and every line of them, which only the orders change.
pub struct Customers;

#[navis::resource(
    input = StoreCustomer,
    relations(
        orders,
        lines(through = Customer::orders),
        last_purchase(through = Customer::orders)
    ),
    sync(wishlist)
)]
impl Resource for Customers {
    type Model = Customer;
    const ICON: Icon = Icon::Contact;
    const GROUP: Option<&'static str> = Some("Sales");

    fn table(table: Table<Customer>) -> Table<Customer> {
        table
            .column(Customer::name)
            .searchable()
            .sortable()
            .column(Customer::email)
            .searchable()
            .copyable()
            .column(Customer::city)
            .searchable()
            .sortable()
            .visible_from(Screen::Desktop)
            .column(Customer::orders)
            .count()
            .label("Orders")
            .sortable()
            .column(Customer::orders)
            .sum(Order::total_cents)
            .label("Spent")
            .money_minor(Currency::USD)
            .sortable()
            .column(Customer::orders)
            .max(Order::placed_at)
            .label("Last order")
            .since()
            .visible_from(Screen::Desktop)
            .column(Customer::lines)
            .sum(OrderLine::quantity)
            .label("Items")
            .visible_from(Screen::Desktop)
            .filter(Customer::orders)
            .at_least()
            .default_sort(Customer::name, Direction::Ascending)
    }

    fn relations(relations: Relations<Customer>) -> Relations<Customer> {
        relations
            .card(Customer::last_purchase)
            .list(Customer::orders)
            .list(Customer::lines)
    }
}

/// What the collection form may write.
#[laravel::input(fills = Collection)]
#[validate(anyone)]
pub struct StoreCollection {
    #[validate(required, max_length(60))]
    pub name: String,
}

/// The collections the shop shows products in, each with the products it holds, which its
/// page lists under the form.
pub struct Collections;

#[navis::resource(input = StoreCollection, relations(products(join = Placement)))]
impl Resource for Collections {
    type Model = Collection;
    const ICON: Icon = Icon::LayoutGrid;
    const GROUP: Option<&'static str> = Some("Shop");

    fn table(table: Table<Collection>) -> Table<Collection> {
        table
            .column(Collection::name)
            .searchable()
            .sortable()
            .column(Collection::products)
            .column(Collection::products)
            .count()
            .label("Count")
            .sortable()
            .filter(Collection::products)
            .presence()
            .default_sort(Collection::name, Direction::Ascending)
    }

    /// A new collection opens in a dialog; an existing one on its page, with its products
    /// listed under the form.
    fn form(form: Form<Collection>) -> Form<Collection> {
        form.create_in(Place::Modal).field(Collection::name)
    }

    fn relations(relations: Relations<Collection>) -> Relations<Collection> {
        relations
            .list(Collection::products)
            .join_toggle(Placement::featured, |featured| joined!(Placement { featured }))
    }
}

/// What the order form may write.
#[laravel::input(fills = Order)]
#[validate(anyone)]
pub struct StoreOrder {
    #[validate(required, max_length(20))]
    pub number: String,
    pub customer_id: i64,
    pub status: OrderStatus,
    #[validate(min_value(0))]
    pub total_cents: i64,
    pub placed_at: Timestamp,
}

/// The shop's orders, each by a customer the form picks; the order's page shows the customer.
pub struct Orders;

#[navis::resource(input = StoreOrder, relations(customer, lines))]
impl Resource for Orders {
    type Model = Order;
    const ICON: Icon = Icon::Receipt;
    const GROUP: Option<&'static str> = Some("Sales");

    /// Figures over the list, a link to the reports in its header, and what an order's status
    /// means beside its page.
    fn screens(screens: Screens<Order>) -> Screens<Order> {
        screens
            .list(|list| {
                list.header_using(async |cx| {
                    Ok(vec![
                        Button::link(cx.text("Reports"), "/admin/reports")
                            .look(navis::Look::Outline)
                            .color(Color::Neutral)
                            .icon(Icon::ChartColumn)
                            .into(),
                    ])
                })
                .above_using(async |cx| {
                    let orders = Order::query().get().await?;
                    let count = |status: OrderStatus| orders.iter().filter(|order| order.status == status).count();
                    Ok(vec![
                        Grid::new(Columns::Four)
                            .add(Stat::new(cx.text("Placed"), count(OrderStatus::Placed)).icon(Icon::Clock))
                            .add(Stat::new(cx.text("Paid"), count(OrderStatus::Paid)).icon(Icon::Wallet))
                            .add(Stat::new(cx.text("Shipped"), count(OrderStatus::Shipped)).icon(Icon::Truck))
                            .add(
                                Stat::new(cx.text("Cancelled"), count(OrderStatus::Cancelled))
                                    .icon(Icon::CircleX)
                                    .color(Color::Danger),
                            )
                            .into(),
                    ])
                })
            })
            .record(|record| {
                record.aside_using(async |cx| {
                    let Some(order) = cx.record() else {
                        return Ok(Vec::new());
                    };
                    let (color, text) = match order.status {
                        OrderStatus::Placed => (Color::Warning, "Waiting for payment."),
                        OrderStatus::Paid => (Color::Info, "Paid: pack and ship it."),
                        OrderStatus::Shipped => (Color::Success, "On its way to the customer."),
                        OrderStatus::Cancelled => (Color::Danger, "Cancelled: nothing to do."),
                    };
                    Ok(vec![
                        Callout::new(cx.text("Status"))
                            .description(cx.text(text))
                            .color(color)
                            .into(),
                    ])
                })
            })
    }

    fn table(table: Table<Order>) -> Table<Order> {
        table
            .column(Order::number)
            .searchable()
            .sortable()
            .copyable()
            .column(Order::customer)
            .show(Customer::name)
            .searchable()
            .sortable()
            .column(Order::status)
            .badge()
            .color(OrderStatus::Placed, Color::Warning)
            .color(OrderStatus::Paid, Color::Success)
            .color(OrderStatus::Shipped, Color::Info)
            .color(OrderStatus::Cancelled, Color::Neutral)
            .column(Order::total_cents)
            .label("Total")
            .money_minor(Currency::USD)
            .sortable()
            .column(Order::placed_at)
            .label("Placed")
            .sortable()
            .filter(Order::status)
            .filter(Order::customer)
            .default_sort(Order::placed_at, Direction::Descending)
    }

    fn form(form: Form<Order>) -> Form<Order> {
        form.create_in(Place::Modal)
            .field(Order::number)
            .field(Order::customer)
            .record_title(|customer: &Customer| format!("{} — {}", customer.name, customer.city))
            .creatable(true)
            .editable(true)
            .field(Order::status)
            .field(Order::total_cents)
            .label("Total")
            .money_minor(Currency::USD)
            .field(Order::placed_at)
            .label("Placed")
    }

    /// The order's page: its number to copy, its money in its own section beside a note.
    fn view(view: RecordView<Order>) -> RecordView<Order> {
        view.columns(Columns::Two)
            .detail(Order::number)
            .copyable()
            .hint("On the invoice")
            .detail(Order::customer)
            .detail(Order::status)
            .detail(Order::placed_at)
            .label("Placed")
            .placeholder("Not placed yet")
            .section("Payment")
            .section_description("What the customer paid, tax included.")
            .aside()
            .detail(Order::total_cents)
            .label("Total")
            .helper("Charged to the card on file.")
    }

    /// The order's customer beside its form, its lines under it.
    fn relations(relations: Relations<Order>) -> Relations<Order> {
        relations.card(Order::customer).list(Order::lines)
    }
}

/// What the order line form may write.
#[laravel::input(fills = OrderLine)]
#[validate(anyone)]
pub struct StoreOrderLine {
    pub order_id: i64,
    pub product_id: i64,
    #[validate(min_value(1))]
    pub quantity: i32,
    #[validate(min_value(0))]
    pub price_cents: i64,
}

/// The products on the orders, reached through an order or a customer.
pub struct OrderLines;

#[navis::resource(input = StoreOrderLine, relations(order, product))]
impl Resource for OrderLines {
    type Model = OrderLine;
    const ICON: Icon = Icon::ListOrdered;
    const IN_MENU: bool = false;

    fn table(table: Table<OrderLine>) -> Table<OrderLine> {
        table
            .column(OrderLine::product)
            .show(Product::name)
            .searchable()
            .sortable()
            .column(OrderLine::order)
            .show(Order::number)
            .searchable()
            .sortable()
            .column(OrderLine::quantity)
            .label("Qty")
            .sortable()
            .column(OrderLine::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .sortable()
    }

    fn form(form: Form<OrderLine>) -> Form<OrderLine> {
        form.create_in(Place::Modal)
            .field(OrderLine::order)
            .field(OrderLine::product)
            .field(OrderLine::quantity)
            .label("Qty")
            .field(OrderLine::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
    }
}

/// The first line of a text, for a tooltip; nothing when there is no text.
fn first_line(text: Option<&str>) -> String {
    text.and_then(|text| text.lines().find(|line| !line.trim().is_empty()))
        .map(|line| line.trim_start_matches(['#', ' ']).to_owned())
        .unwrap_or_default()
}

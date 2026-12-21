//! The shop's resources in the panel.

use laravel::auth::{Access, policy};
use laravel::db::Builder;
use laravel::hash::{self, Password};
use laravel::http::{Request, UploadedFile};
use laravel::model::{CreateBuilder, MorphType, joined};
use laravel::queue;
use laravel::time::civil::{Date, Time};
use laravel::time::{SignedDuration, Timestamp};
use laravel::validation::{DatabaseRules, Rule, Rules, Sometimes, ValidatesRequest};
use navis::block::{Badge, Button, Grid, Stat};
use navis::{
    Action, ActionName, Actions, Color, Columns, Currency, Direction, Done, Empty, FileKind, Filled, Form, Icon,
    MenuGroup, MenuParent, MorphKind, Notice, Operation, PageContext, Parent, Place, RecordContext, RecordView,
    Relations, Resource, RowActions, RowForm, Screen, Screens, Shown, Table, Values, Window,
};

use navis_stock_level::{StockCountFields, StockLevelColumns, StockLevelFilters};
use std::collections::BTreeMap;

use crate::invoices::SendInvoice;
use crate::models::{
    Address, BoxItem, Category, Collection, Customer, Finish, Note, Noted, Order, OrderLine, OrderStatus, Origin,
    Placement, Product, Status, User,
};

/// The menu's groups, each defined once and named by the resources and pages in it.
pub const SHOP: MenuGroup = MenuGroup::new("Shop").icon(Icon::Store).collapsible();
pub const SALES: MenuGroup = MenuGroup::new("Sales").icon(Icon::Wallet).sort(1).collapsible();

/// Puts an archived product back on sale: in the product's menu, and as "Undo" in the notice
/// that says it was archived.
pub const UNARCHIVE: ActionName<Products> = ActionName::new("unarchive");

/// What the product form may write.
#[laravel::input(fills = Product)]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct StoreProduct {
    #[validate(required, max_length(80))]
    pub name: String,
    /// Set once: the edit form shows it but doesn't send it.
    #[validate(required, max_length(20), unique(Product::sku))]
    pub sku: Sometimes<String>,
    pub category: Category,
    pub origin: Option<Origin>,
    #[validate(min_value(0))]
    pub price_cents: i64,
    /// Not everyone's to see: missing from the form then, and the record keeps its own.
    #[validate(min_value(0))]
    pub cost_cents: Option<i64>,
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
    #[validate(max_items(8), distinct, each(max_length(24)))]
    pub tags: Vec<String>,
    pub finishes: Vec<Finish>,
    #[validate(max_items(20))]
    pub contents: Vec<BoxItem>,
    #[validate(each(max_length(60)))]
    pub specs: BTreeMap<String, String>,
    #[fill(skip)]
    #[validate(max_items(10))]
    pub collections: Vec<i64>,
}

/// What restocking a product asks: how many came in.
#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Restock {
    #[validate(min_value(1), max_value(10_000))]
    pub quantity: i32,
    /// The time of day the delivery came.
    pub arrived: Option<Time>,
    #[validate(max_length(200))]
    pub note: Option<String>,
}

/// Who sees what a product costs the shop, in the table, the form and on its page.
fn sees_costs(cx: &PageContext<User>) -> bool {
    cx.user().sees_costs
}

pub struct Products;

#[navis::resource(
    input = StoreProduct,
    files(photo, gallery),
    relations(notes),
    sync(collections(join = Placement))
)]
impl Resource for Products {
    type Model = Product;
    const ICON: Icon = Icon::Package;
    const GROUP: Option<MenuGroup> = Some(SHOP);

    /// What was ordered stays, so that its orders can still name it: it is archived instead.
    async fn allowed(_cx: &PageContext<User>, operation: Operation<'_, Product>) -> navis::Result<Access> {
        if let Operation::Delete(product) = operation {
            let ordered = OrderLine::query().filter(OrderLine::product_id.eq(product.id));
            if ordered.exists().await? {
                return Ok(Access::deny("It is on orders: archive it instead"));
            }
        }
        Ok(Access::allow())
    }

    async fn destroy(_cx: RecordContext<User, Product>, product: Product) -> navis::Result<()> {
        product.notes().delete().await?;
        product.delete().await
    }

    fn table(table: Table<Product>) -> Table<Product> {
        table
            .column(Product::photo)
            .image()
            .column(Product::name)
            .searchable()
            .sortable()
            .helper(|product: &Product| product.sku.clone())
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
                    .column(Product::cost_cents)
                    .label("Cost")
                    .money_minor(Currency::USD)
                    .sortable()
                    .hidden_by_default()
                    .allowed(sees_costs)
                    .column(Product::stock)
                    .stock_level(5)
                    .sortable()
                    .toggleable()
                    .editable()
                    .computed("stock_value", |product: &Product| {
                        product.price_cents * i64::from(product.stock)
                    })
                    .label("Stock value")
                    .money_minor(Currency::USD)
                    .hidden_by_default()
            })
            .column(Product::status)
            .badge()
            .color_for(Status::Active, Color::Success)
            .color_for(Status::Draft, Color::Warning)
            .color_for(Status::Archived, Color::Neutral)
            .editable()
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
            .default_value(Status::Active)
            .default_value(Status::Draft)
            .filter(Product::category)
            .filter(Product::collections)
            .filter(Product::origin)
            .filter(Product::is_featured)
            .filter(Product::price_cents)
            .filter(Product::stock)
            .low_stock(5)
            .filter(Product::released_on)
            .filter(Product::updated_at)
            .default_sort(Product::name, Direction::Ascending)
            .export_csv()
    }

    fn actions(actions: Actions<Product>) -> Actions<Product> {
        actions
            .row(
                Action::replicate()
                    .except([Product::sku])
                    .on_record()
                    .shown(Shown::Inline),
            )
            .row(
                Action::new("Restock")
                    .icon(Icon::PackagePlus)
                    .color(Color::Success)
                    .confirm("How many :title came in?")
                    .allowed(|cx: &RecordContext<User, Product>| cx.record().status != Status::Archived)
                    .on_record()
                    .run(async |cx: RecordContext<User, Product>, restock: Restock| {
                        let mut product = cx.into_record();
                        let stock = product.stock.saturating_add(restock.quantity);
                        product.update().stock(stock).await?;
                        Ok(Done::notice("Restocked"))
                    })
                    .form(|form| {
                        form.field(Restock::arrived)
                            .label("Arrived at")
                            .field(Restock::note)
                            .helper("Kept with the delivery, not shown in the shop.")
                    }),
            )
            .row(
                Action::new("Feature")
                    .icon(Icon::Star)
                    .color(Color::Warning)
                    .confirm("Show :title on the shop's front page?")
                    .allowed(|cx: &RecordContext<User, Product>| {
                        let product = cx.record();
                        !product.is_featured && product.status == Status::Active
                    })
                    .on_record()
                    .run(async |cx: RecordContext<User, Product>| {
                        let mut product = cx.into_record();
                        product.update().is_featured(true).await?;
                        Ok(Done::notice("Featured"))
                    }),
            )
            .row(
                Action::new("archive")
                    .icon(Icon::Archive)
                    .shown(Shown::Menu)
                    .allowed(|cx: &RecordContext<User, Product>| cx.record().status == Status::Active)
                    .on_record()
                    .run(async |cx: RecordContext<User, Product>| {
                        let mut product = cx.record().clone();
                        product.update().status(Status::Archived).await?;
                        Ok(Done::notice(
                            Notice::new("Archived")
                                .body(cx.text("Archived products stay out of the shop."))
                                .actions([Button::action(UNARCHIVE, &product).label("Undo").icon(Icon::Undo2)]),
                        ))
                    }),
            )
            .row(
                Action::new(UNARCHIVE)
                    .label("Put back on sale")
                    .icon(Icon::Undo2)
                    .shown(Shown::Menu)
                    .allowed(|cx: &RecordContext<User, Product>| cx.record().status == Status::Archived)
                    .on_record()
                    .run(async |cx: RecordContext<User, Product>| {
                        let mut product = cx.into_record();
                        product.update().status(Status::Active).await?;
                        Ok(Done::notice("Back on sale"))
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
                    .run_many(async |cx: PageContext<User>, products: Vec<Product>| {
                        for mut product in products {
                            product.update().status(Status::Archived).is_featured(false).await?;
                        }
                        Ok(Done::notice(
                            Notice::new("Archived")
                                .color(Color::Info)
                                .body(cx.text("Archived products stay out of the shop.")),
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
            .disabled_on_edit()
            .suffix_action(Action::new("Generate a SKU").icon(Icon::WandSparkles).run_form(
                async |_product: Option<Product>, form: Values<Product>| {
                    // The category the form holds now gives the SKU its first letters; the
                    // shop's own before one is chosen.
                    let category = form.text(Product::category).unwrap_or("hs");
                    let letters: String = category.chars().take(3).collect();
                    let sku = format!("{}-{}", letters.to_uppercase(), laravel::str::random(5).to_uppercase());
                    Ok(Filled::set(Product::sku, sku))
                },
            ))
            .field(Product::category)
            .searchable()
            .field(Product::origin)
            .label("Made in")
            .tab("Pricing")
            .icon(Icon::Tag)
            .section("Price and stock")
            .columns(Columns::Three)
            .field(Product::price_cents)
            .label("Price")
            .money_minor(Currency::USD)
            .field(Product::cost_cents)
            .label("Cost")
            .money_minor(Currency::USD)
            .allowed(sees_costs)
            .field(Product::stock)
            .stock_count()
            .field(Product::sale_ends_at)
            .label("Sale ends")
            .tab("Shop page")
            .icon(Icon::Eye)
            .section("Visibility")
            .description("Who sees the product in the shop, and since when.")
            .field(Product::status)
            .buttons()
            .field(Product::is_featured)
            .label("Featured")
            .helper("Shown on the shop's front page.")
            .field(Product::released_on)
            .label("Released")
            .visible_when(Product::status, Status::Active)
            .section("Details")
            .description("What the shop page shows under the photo.")
            .collapsible()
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
            .field(StoreProduct::photo)
            .accept(FileKind::Image)
            .helper("PNG, JPG or WebP, up to 4 MB.")
            .wide()
            .field(StoreProduct::gallery)
            .accept(FileKind::Image)
            .helper("Up to 8 more photos, 4 MB each.")
            .wide()
    }
}

/// Who a new account is: an admin adds one with a password of its own.
#[laravel::input(fills = User)]
#[validate(anyone)]
pub struct StoreUser {
    #[validate(required, max_length(80))]
    pub name: String,
    #[validate(required, email, unique(User::email))]
    pub email: String,
    pub is_admin: bool,
    #[fill(skip)]
    #[validate(required, min_length(8))]
    pub password: Password,
}

/// Generated from the model: every column the model shows. Its policy lets admins delete anyone
/// but themselves; a new account is created in a dialog, and is not edited in the panel.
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

    /// The password is stored as its hash.
    async fn store(_cx: PageContext<User>, input: &StoreUser, create: CreateBuilder<User>) -> navis::Result<User> {
        create
            .set(User::password, hash::make(input.password.as_str()).await?)
            .await
    }

    fn form(form: Form<User>) -> Form<User> {
        form.create_in(Place::Modal)
    }

    /// A few values: the page opens over the table.
    fn view(view: RecordView<User>) -> RecordView<User> {
        view.open_in(Place::Modal)
    }
}

/// What the customer form may write.
#[laravel::input(fills = Customer)]
#[derive(navis::Fields)]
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

impl ValidatesRequest for StoreCustomer {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        // The customer being changed keeps its own; a new one has no key.
        let key: Option<i64> = request.route_as("key")?;
        Ok(rules.field("email", [Rule::unique(Customer::email).ignore(key)]))
    }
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
    const GROUP: Option<MenuGroup> = Some(SALES);

    /// Under the customer's name in the panel's search.
    fn description(customer: &Customer) -> Option<String> {
        Some(format!("{}, {}", customer.email, customer.city))
    }

    /// A customer with orders stays, so that the orders can still name them.
    async fn allowed(_cx: &PageContext<User>, operation: Operation<'_, Customer>) -> navis::Result<Access> {
        if let Operation::Delete(customer) = operation
            && customer.orders().exists().await?
        {
            return Ok(Access::deny("They have orders"));
        }
        Ok(Access::allow())
    }

    async fn destroy(_cx: RecordContext<User, Customer>, customer: Customer) -> navis::Result<()> {
        Address::query()
            .filter(Address::customer_id.eq(customer.id))
            .delete()
            .await?;
        customer.delete().await
    }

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

    /// The form says whose it is wherever it opens: on its page, and over an order's form when its
    /// picker creates a customer.
    fn form(form: Form<Customer>) -> Form<Customer> {
        form.window(
            Window::new()
                .icon(Icon::Contact)
                .description("Who buys, and where the invoices and the parcels go."),
        )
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
#[derive(navis::Fields)]
pub struct StoreCollection {
    #[validate(required, max_length(60))]
    pub name: String,
    #[validate(regex(r"\A#([0-9A-Fa-f]{3}|[0-9A-Fa-f]{6})\z"))]
    pub color: Option<String>,
}

impl ValidatesRequest for StoreCollection {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        // The collection being changed keeps its own; a new one has no key.
        let key: Option<i64> = request.route_as("key")?;
        Ok(rules.field("name", [Rule::unique(Collection::name).ignore(key)]))
    }
}

/// The collections the shop shows products in, in the order the shop shows them, each with the
/// products it holds, which its page lists under the form.
pub struct Collections;

#[navis::resource(input = StoreCollection, relations(products(join = Placement)))]
impl Resource for Collections {
    type Model = Collection;
    const ICON: Icon = Icon::LayoutGrid;
    const GROUP: Option<MenuGroup> = Some(SHOP);
    const UNDER: Option<MenuParent> = Some(MenuParent::resource::<Products>());

    fn table(table: Table<Collection>) -> Table<Collection> {
        table
            .column(Collection::name)
            .searchable()
            .sortable()
            .column(Collection::color)
            .swatch()
            .toggleable()
            .column(Collection::products)
            .column(Collection::products)
            .count()
            .label("Count")
            .sortable()
            .filter(Collection::products)
            .presence()
            .reorderable_rows(Collection::position)
    }

    /// A new collection opens in a dialog; an existing one on its page, with its products
    /// listed under the form.
    fn form(form: Form<Collection>) -> Form<Collection> {
        form.create_in(Place::Modal)
            .field(Collection::name)
            .field(Collection::color)
            .placeholder("#1f7a4d")
            .helper("The colour of its labels in the shop.")
    }

    fn relations(relations: Relations<Collection>) -> Relations<Collection> {
        relations
            .list(Collection::products)
            .join_toggle(Placement::featured, |featured| joined!(Placement { featured }))
    }
}

/// What the address form may write.
#[laravel::input(fills = Address)]
#[validate(anyone)]
pub struct StoreAddress {
    pub customer_id: i64,
    #[validate(required, max_length(120))]
    pub street: String,
    #[validate(required, max_length(60))]
    pub city: String,
}

/// Where the customers' parcels go; an order picks one of its own customer's. An address lists its
/// orders, and takes more of that customer's from their other addresses.
pub struct Addresses;

#[navis::resource(input = StoreAddress, relations(customer, orders))]
impl Resource for Addresses {
    type Model = Address;
    const ICON: Icon = Icon::MapPin;
    const GROUP: Option<MenuGroup> = Some(SALES);
    const UNDER: Option<MenuParent> = Some(MenuParent::resource::<Customers>());

    fn title(address: &Address) -> String {
        format!("{}, {}", address.street, address.city)
    }

    fn table(table: Table<Address>) -> Table<Address> {
        table
            .column(Address::street)
            .searchable()
            .column(Address::city)
            .searchable()
            .sortable()
            .column(Address::customer)
            .show(Customer::name)
            .searchable()
            .default_sort(Address::street, Direction::Ascending)
    }

    fn relations(relations: Relations<Address>) -> Relations<Address> {
        relations
            .list(Address::orders)
            .without_create()
            .attachable()
            .detachable()
    }
}

/// One line of the order form: a product, how many and at what price.
#[laravel::input(fills = OrderLine)]
pub struct OrderFormLine {
    #[fill(skip)]
    pub id: Option<i64>,
    pub product_id: i64,
    #[validate(min_value(1))]
    pub quantity: i32,
    #[validate(min_value(0))]
    pub price_cents: i64,
}

/// What the order form may write.
#[laravel::input(fills = Order)]
#[derive(navis::Fields)]
pub struct StoreOrder {
    #[validate(required, max_length(20))]
    pub number: String,
    pub customer_id: i64,
    pub address_id: Option<i64>,
    pub status: OrderStatus,
    #[validate(min_value(0))]
    pub total_cents: i64,
    pub placed_at: Timestamp,
    #[fill(skip)]
    #[validate(max_items(20))]
    pub lines: Vec<OrderFormLine>,
}

impl ValidatesRequest for StoreOrder {
    async fn authorize(_request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }

    async fn rules(&self, request: &Request, rules: Rules) -> laravel::Result<Rules> {
        // The order being changed keeps its own; a new one has no key.
        let key: Option<i64> = request.route_as("key")?;
        Ok(rules.field("number", [Rule::unique(Order::number).ignore(key)]))
    }
}

/// What a refund asks.
#[laravel::input]
#[validate(anyone)]
#[derive(navis::Fields)]
pub struct Refund {
    #[validate(required, max_length(200))]
    pub reason: String,
}

/// The shop's orders, each by a customer the form picks, with the lines the form writes; the
/// order's page shows the customer.
pub struct Orders;

#[navis::resource(input = StoreOrder, relations(customer, address, notes), rows(lines))]
impl Resource for Orders {
    type Model = Order;
    const ICON: Icon = Icon::Receipt;
    const GROUP: Option<MenuGroup> = Some(SALES);
    const SORT: i32 = -1;

    /// Every order with its customer, whose name the panel's search shows under the number.
    fn query(query: Builder<Order>, _user: &User) -> Builder<Order> {
        query.with(Order::customer)
    }

    fn description(order: &Order) -> Option<String> {
        Some(order.customer.name.clone())
    }

    /// How many paid orders wait to be shipped.
    async fn badge(cx: PageContext<User>) -> navis::Result<Option<Badge>> {
        let paid = Order::query()
            .filter(Order::status.eq(OrderStatus::Paid))
            .count()
            .await?;
        Ok((paid > 0).then(|| {
            Badge::new(paid.to_string())
                .color(Color::Warning)
                .tooltip(cx.text("Waiting to be shipped"))
        }))
    }

    /// Figures over the list and a link to the reports in its header.
    fn screens(screens: Screens<Order>) -> Screens<Order> {
        screens.list(|list| {
            list.header(
                Button::link("Reports", navis::url::page::<crate::reports::reports>())
                    .look(navis::Look::Outline)
                    .color(Color::Neutral)
                    .icon(Icon::ChartColumn),
            )
            .above_using(async || {
                let orders = Order::query().get().await?;
                let count = |status: OrderStatus| orders.iter().filter(|order| order.status == status).count();
                Ok(vec![
                    Grid::new(Columns::Four)
                        .add(Stat::new("Placed", count(OrderStatus::Placed)).icon(Icon::Clock))
                        .add(Stat::new("Paid", count(OrderStatus::Paid)).icon(Icon::Wallet))
                        .add(Stat::new("Shipped", count(OrderStatus::Shipped)).icon(Icon::Ship))
                        .add(Stat::new("Delivered", count(OrderStatus::Delivered)).icon(Icon::PackageCheck))
                        .into(),
                ])
            })
        })
    }

    /// An order goes with its lines and notes.
    async fn destroy(_cx: RecordContext<User, Order>, order: Order) -> navis::Result<()> {
        order.lines().delete().await?;
        order.notes().delete().await?;
        order.delete().await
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
            .color_for(OrderStatus::Placed, Color::Warning)
            .color_for(OrderStatus::Paid, Color::Success)
            .color_for(OrderStatus::Shipped, Color::Info)
            .color_for(OrderStatus::Delivered, Color::Success)
            .color_for(OrderStatus::Cancelled, Color::Neutral)
            .column(Order::total_cents)
            .label("Total")
            .money_minor(Currency::USD)
            .sortable()
            .footer_sum()
            .footer_avg()
            .column(Order::placed_at)
            .label("Placed")
            .sortable()
            .footer_range()
            .tab("Unpaid", Order::status.eq(OrderStatus::Placed))
            .tab("To ship", Order::status.eq(OrderStatus::Paid))
            .tab_using("Last 90 days", async || {
                let start = laravel::now().timestamp() - SignedDuration::from_hours(90 * 24);
                Ok(Order::placed_at.ge(start))
            })
            .filter(Order::status)
            .filter(Order::customer)
            .group_rows_by(Order::status)
            .group_rows_by(Order::customer)
            .group_rows_by(Order::placed_at)
            .default_sort(Order::placed_at, Direction::Descending)
    }

    fn form(form: Form<Order>) -> Form<Order> {
        form.create_in(Place::Modal)
            .precognitive(true)
            .step("Customer")
            .description("Who the order is for.")
            .field(Order::number)
            .field(Order::customer)
            .record_title(|customer: &Customer| format!("{} — {}", customer.name, customer.city))
            .creatable(true)
            .editable(true)
            .field(Order::address)
            .options_for(Order::customer, |addresses, customer: i64| {
                addresses.filter(Address::customer_id.eq(customer))
            })
            .helper("One of the customer's addresses.")
            .step("Products")
            .field(Order::lines)
            .row(|line: RowForm<OrderLine, OrderFormLine>| {
                line.field(OrderLine::product)
                    .options(|products| products.filter(Product::status.eq(Status::Active)))
                    .field(OrderLine::quantity)
                    .label("Qty")
                    .field(OrderLine::price_cents)
                    .label("Price")
                    .money_minor(Currency::USD)
            })
            .step("Payment")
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
            .date()
            .placeholder("Not placed yet")
            .section("Payment")
            .description("What the customer paid, tax included.")
            .aside()
            .detail(Order::total_cents)
            .label("Total")
            .money_minor(Currency::USD)
            .helper("Charged to the card on file.")
            .section("Products")
            .detail(Order::lines)
            .wide()
    }

    /// The invoices of the selected orders, each mailed by a job of its own while a notice says
    /// how many are sent; a refund, whose window says which order it is and when the money comes;
    /// and a reminder to the order's customer, in the row's menu. From the customer's list of
    /// orders the customer is the list's record, read already; from the orders' table it is read
    /// here.
    fn actions(actions: Actions<Order>) -> Actions<Order> {
        actions
            .row(Action::new("Send a reminder").icon(Icon::Mail).shown(Shown::Menu).run(
                async |cx: RecordContext<User, Order>, customer: Option<Parent<Customer>>| {
                    let customer = match customer {
                        Some(customer) => Some(customer.into_record()),
                        None => Customer::find(cx.record().customer_id).await?,
                    };
                    let email = customer.map(|customer| customer.email).unwrap_or_default();
                    Ok(Done::notice(Notice::new("Reminder sent").body(email)))
                },
            ))
            .row(
                Action::new("Refund")
                    .icon(Icon::Undo2)
                    .shown(Shown::Menu)
                    .description("The customer gets the money in three to five days.")
                    .allowed(|cx: &RecordContext<User, Order>| match cx.record().status {
                        OrderStatus::Paid | OrderStatus::Shipped => Access::allow(),
                        OrderStatus::Placed => Access::deny("Nothing has been paid yet"),
                        OrderStatus::Delivered | OrderStatus::Cancelled => false.into(),
                    })
                    .on_record()
                    .run(async |cx: RecordContext<User, Order>, refund: Refund| {
                        let mut order = cx.into_record();
                        order.update().status(OrderStatus::Cancelled).await?;
                        Ok(Done::notice(Notice::new("Refunded").body(refund.reason)))
                    })
                    .form(|form| form.field(Refund::reason).textarea())
                    .window(Window::new().heading("Refund :title").icon(Icon::Wallet)),
            )
            .bulk(
                Action::new("send-invoices")
                    .label("Email the invoices")
                    .icon(Icon::Send)
                    .run_many(async |orders: Vec<Order>| {
                        let invoices = orders.iter().map(|order| SendInvoice { order_id: order.id });
                        let batch = queue::batch(invoices).allow_failures().await?;
                        let notice = Notice::new("Emailing the invoices")
                            .progress(batch)
                            .then("The invoices are sent")
                            .cancellable();
                        Ok(Done::notice(notice))
                    }),
            )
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
            .footer_sum()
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

/// What the note form may write.
#[laravel::input(fills = Note)]
#[validate(anyone)]
pub struct StoreNote {
    #[validate(required, max_length(500))]
    pub body: String,
    pub about_type: MorphKind<MorphType<Noted>>,
    pub about_id: i64,
}

/// The notes on the products and the orders, each also listed under what it is about.
pub struct Notes;

#[navis::resource(input = StoreNote, relations(about))]
impl Resource for Notes {
    type Model = Note;
    const ICON: Icon = Icon::MessageSquare;
    const GROUP: Option<MenuGroup> = Some(SALES);
    const SORT: i32 = 1;

    fn title(note: &Note) -> String {
        first_line(Some(&note.body))
    }

    fn table(table: Table<Note>) -> Table<Note> {
        table
            .column(Note::body)
            .label("Note")
            .searchable()
            .column(Note::about)
            .column(Note::created_at)
            .label("Written")
            .since()
            .sortable()
            .filter(Note::about)
            .default_sort(Note::created_at, Direction::Descending)
            .export_csv()
    }

    fn form(form: Form<Note>) -> Form<Note> {
        form.create_in(Place::Modal)
            .field(Note::about)
            .wide()
            .field(Note::body)
            .label("Note")
            .textarea()
            .wide()
    }
}

/// The first line of a text, for a tooltip; nothing when there is no text.
fn first_line(text: Option<&str>) -> String {
    text.and_then(|text| text.lines().find(|line| !line.trim().is_empty()))
        .map(|line| line.trim_start_matches(['#', ' ']).to_owned())
        .unwrap_or_default()
}
